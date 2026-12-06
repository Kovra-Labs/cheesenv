//! CheesEnv's command launcher for Windows (`<data>/bin/<cmd>.exe`).
//!
//! Windows has no usable symlinks for normal users and Node.js (npm), among
//! others, refuses to run `.cmd` files, so every command whose program is an
//! `.exe` gets a copy of this launcher. It reads the program's path from the
//! `<cmd>.shim` file next to it, runs it with the exact command-line arguments
//! it was given and the same console, and exits with its exit code.
//!
//! Built by `build.rs` with plain `rustc` (standard library only, static CRT)
//! and embedded in the app.

use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::{exit, Command};

type Handle = *mut core::ffi::c_void;

#[repr(C)]
#[derive(Default)]
struct BasicLimits {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct ExtendedLimits {
    basic: BasicLimits,
    io_counters: [u64; 6],
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
const JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK: u32 = 0x1000;

#[link(name = "kernel32")]
extern "system" {
    fn GetCommandLineW() -> *const u16;
    fn SetConsoleCtrlHandler(handler: *const core::ffi::c_void, add: i32) -> i32;
    fn CreateJobObjectW(attributes: *const core::ffi::c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *const core::ffi::c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
}

fn fail(msg: &str) -> ! {
    eprintln!("cheesenv shim: {msg}");
    exit(1)
}

/// The command line after the program name, exactly as it was typed, so
/// quoting reaches the program unchanged. The program name follows simpler
/// rules than the arguments: up to the closing quote, or the first blank.
fn raw_arguments() -> Vec<u16> {
    // SAFETY: the process command line stays valid for the process lifetime.
    let line = unsafe {
        let p = GetCommandLineW();
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        std::slice::from_raw_parts(p, n)
    };
    let (space, tab, quote) = (b' ' as u16, b'\t' as u16, b'"' as u16);
    let mut i = 0;
    if line.first() == Some(&quote) {
        i = line[1..].iter().position(|&c| c == quote).map_or(line.len(), |p| p + 2);
    } else {
        while i < line.len() && line[i] != space && line[i] != tab {
            i += 1;
        }
    }
    while i < line.len() && (line[i] == space || line[i] == tab) {
        i += 1;
    }
    line[i..].to_vec()
}

/// A job that ends the program if this launcher is killed (e.g. by a
/// timeout in the calling tool). Programs it starts itself break away, so a
/// background daemon started by git or a dev server is left alone.
fn kill_with_launcher(child: Handle) {
    // SAFETY: plain Win32 calls with valid arguments; failures only skip this.
    unsafe {
        let job = CreateJobObjectW(core::ptr::null(), core::ptr::null());
        if job.is_null() {
            return;
        }
        let mut info = ExtendedLimits::default();
        info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
        let ok = SetInformationJobObject(
            job,
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
            &info as *const ExtendedLimits as *const core::ffi::c_void,
            core::mem::size_of::<ExtendedLimits>() as u32,
        );
        if ok != 0 {
            AssignProcessToJobObject(job, child);
        }
        // The handle stays open until this launcher exits.
    }
}

fn main() {
    let me = std::env::current_exe().unwrap_or_else(|e| fail(&e.to_string()));
    let config = me.with_extension("shim");
    let target = std::fs::read_to_string(&config).unwrap_or_else(|e| fail(&format!("{}: {e}", config.display())));
    let target = target.lines().next().unwrap_or("").trim();
    if target.is_empty() {
        fail(&format!("{}: no program", config.display()));
    }

    let mut cmd = Command::new(target);
    let args = raw_arguments();
    if !args.is_empty() {
        cmd.raw_arg(String::from_utf16_lossy(&args));
    }
    // Ctrl+C reaches the program through the shared console; the launcher
    // itself waits for it to finish instead of dying first. A handler (not
    // the inherited "ignore" flag), so the program still gets Ctrl+C.
    extern "system" fn handled(_event: u32) -> i32 {
        1
    }
    // SAFETY: registers a valid handler function for this process only.
    unsafe { SetConsoleCtrlHandler(handled as *const core::ffi::c_void, 1) };
    let mut child = cmd.spawn().unwrap_or_else(|e| fail(&format!("{target}: {e}")));
    kill_with_launcher(child.as_raw_handle() as Handle);
    let status = child.wait().unwrap_or_else(|e| fail(&e.to_string()));
    exit(status.code().unwrap_or(1))
}
