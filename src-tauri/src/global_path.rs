//! Puts CheesEnv's command folder (`<data>/bin`, the runtimes' shims) first on
//! the user's own PATH, so its tools work in any terminal, not only the built-in one.
//! Windows: the per-user `Path` value in HKCU\Environment (no admin rights).
//! macOS/Linux: a marked block in the shell start-up files (bash, zsh, sh,
//! fish) and, on Linux, the graphical session's environment (environment.d).
//!
//! `inspect` lists every program a new terminal would find for a command, so
//! the user can keep a copy installed earlier, and the result can be checked.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{AppError, AppResult};

/// Whether `dir` is on the user's persistent PATH.
pub fn contains(dir: &Path) -> bool {
    imp::contains(dir)
}

/// Puts `dir` in front of the user's persistent PATH (moved there when present).
pub fn add(dir: &Path) -> AppResult<()> {
    let text = dir.to_string_lossy();
    if text.is_empty() || !dir.is_absolute() || text.contains(['\r', '\n', '\0']) || (cfg!(windows) && text.contains(';')) {
        return Err(AppError::InvalidInput("data_dir".into()));
    }
    imp::add(dir)
}

/// Removes `dir` from the user's persistent PATH.
pub fn remove(dir: &Path) -> AppResult<()> {
    imp::remove(dir)
}

/// At start: rewrites an entry made by an older CheesEnv in the current form
/// (only when the user had added it).
pub fn refresh(dir: &Path) {
    if cfg!(unix) && contains(dir) {
        if let Err(e) = add(dir) {
            eprintln!("[cheesenv] PATH refresh: {e}");
        }
    }
}

/// Where a program found on PATH comes from.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// CheesEnv's command folder (or a folder inside its data folder).
    Cheesenv,
    /// The user's own folders (home, per-user PATH).
    User,
    /// System-wide folders (`/usr/bin`, the Windows system PATH).
    System,
}

#[derive(Debug, Clone, Serialize)]
pub struct Found {
    pub path: String,
    pub scope: Scope,
    /// Still runs before CheesEnv's copy once CheesEnv's folder is on PATH
    /// (Windows searches the system PATH before the user's).
    pub takes_priority: bool,
    /// First line of `<program> --version` (only for other installs).
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommandPaths {
    pub command: String,
    /// In search order: the first one is what a new terminal runs.
    pub found: Vec<Found>,
}

/// Every program named like `commands` that a new terminal finds, in search
/// order. `probe` is the command whose other installs get a version (and the
/// arguments that print it). Slow (starts the user's shell): run it off the UI thread.
pub fn inspect(shim_dir: &Path, data_root: &Path, commands: &[String], probe: Option<(&str, &[&str])>) -> Vec<CommandPaths> {
    let mut dirs: Vec<(PathBuf, Scope)> = Vec::new();
    for (dir, scope) in imp::terminal_path() {
        let scope = if same_dir(&dir.to_string_lossy(), &shim_dir.to_string_lossy()) || dir.starts_with(data_root) {
            Scope::Cheesenv
        } else {
            scope
        };
        if !dir.as_os_str().is_empty() && !dirs.iter().any(|(d, _)| d == &dir) {
            dirs.push((dir, scope));
        }
    }
    let priority = priority_after_add(&dirs, shim_dir);
    commands
        .iter()
        .map(|cmd| {
            let mut seen: Vec<PathBuf> = Vec::new();
            let mut found = Vec::new();
            for (i, (dir, scope)) in dirs.iter().enumerate() {
                for file in executables(dir, cmd) {
                    // `/bin` → `/usr/bin` and similar links name the same program twice.
                    let real = std::fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
                    if seen.contains(&real) {
                        continue;
                    }
                    seen.push(real);
                    let version = match probe {
                        Some((name, args)) if name == cmd && *scope != Scope::Cheesenv => program_version(&file, args),
                        _ => None,
                    };
                    found.push(Found {
                        path: file.display().to_string(),
                        scope: *scope,
                        takes_priority: *scope != Scope::Cheesenv && priority[i],
                        version,
                    });
                }
            }
            CommandPaths { command: cmd.clone(), found }
        })
        .collect()
}

/// For each folder: whether it comes before CheesEnv's once that is added.
/// Unix: CheesEnv's goes first. Windows: first in the user PATH, which comes
/// after the system PATH (unless the user put CheesEnv's folder there).
fn priority_after_add(dirs: &[(PathBuf, Scope)], shim_dir: &Path) -> Vec<bool> {
    let shim = shim_dir.to_string_lossy();
    let is_shim = |d: &Path| same_dir(&d.to_string_lossy(), &shim);
    if !cfg!(windows) {
        return vec![false; dirs.len()];
    }
    let in_system = dirs.iter().position(|(d, s)| *s == Scope::System && is_shim(d));
    dirs.iter()
        .enumerate()
        .map(|(i, (_, scope))| match in_system {
            Some(at) => i < at,
            None => *scope == Scope::System,
        })
        .collect()
}

/// Programs `cmd` in `dir` a shell would run.
fn executables(dir: &Path, cmd: &str) -> Vec<PathBuf> {
    if cfg!(windows) {
        let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        exts.split(';')
            .filter(|e| e.starts_with('.') && e.len() > 1)
            .map(|e| dir.join(format!("{cmd}{}", e.to_ascii_lowercase())))
            // App execution aliases (WindowsApps) are reparse points: test the link itself.
            .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir()))
            .collect()
    } else {
        let file = dir.join(cmd);
        is_executable(&file).then_some(file).into_iter().collect()
    }
}

#[cfg(unix)]
fn is_executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(file: &Path) -> bool {
    file.is_file()
}

/// First line `program args…` prints (stdout, else stderr), within 4 seconds.
fn program_version(program: &Path, args: &[&str]) -> Option<String> {
    // Windows Store stubs ("python was not found") would only open the Store.
    if program.to_string_lossy().to_ascii_lowercase().contains(r"\microsoft\windowsapps\") {
        return None;
    }
    let mut cmd = Command::new(program);
    cmd.args(args);
    let out = run_with_timeout(cmd, Duration::from_secs(4))?;
    [out.0, out.1]
        .iter()
        .flat_map(|b| String::from_utf8_lossy(b).lines().map(str::trim).find(|l| !l.is_empty()).map(String::from))
        .next()
        .map(|l| l.chars().take(120).collect())
}

/// Runs `cmd` (stdin closed), returning (stdout, stderr), or `None` when it
/// cannot start or takes longer than `timeout` (it is then killed).
fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Option<(Vec<u8>, Vec<u8>)> {
    use std::io::Read;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let (tx, rx) = std::sync::mpsc::channel();
    for (i, pipe) in [child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>), child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>)]
        .into_iter()
        .enumerate()
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                // Capped: a start-up file printing endlessly cannot fill memory.
                let _ = p.by_ref().take(1 << 20).read_to_end(&mut buf);
            }
            let _ = tx.send((i, buf));
        });
    }
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    // A background program the shell started may keep a pipe open: do not wait for it.
    let mut out = (Vec::new(), Vec::new());
    for _ in 0..2 {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok((0, b)) => out.0 = b,
            Ok((_, b)) => out.1 = b,
            Err(_) => break,
        }
    }
    Some(out)
}

/// Paths compare without a trailing separator (and case-insensitively on Windows).
fn same_dir(entry: &str, dir: &str) -> bool {
    let trim = |s: &str| s.trim().trim_end_matches(['/', '\\']).to_string();
    let (a, b) = (trim(entry), trim(dir));
    if cfg!(windows) {
        a.eq_ignore_ascii_case(&b)
    } else {
        a == b
    }
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use super::{same_dir, Scope};
    use crate::error::{AppError, AppResult};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const USER_KEY: &str = r"HKCU\Environment";
    const SYSTEM_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment";

    /// A raw (unexpanded) `Path` value, read with `reg.exe` (fast, no PowerShell).
    fn reg_path(key: &str) -> String {
        let out = Command::new("reg.exe")
            .args(["query", key, "/v", "Path"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let Ok(out) = out else { return String::new() };
        let text = String::from_utf8_lossy(&out.stdout);
        text.lines()
            .find_map(|l| {
                // `    Path    REG_EXPAND_SZ    C:\a;C:\b`
                let l = l.trim_start();
                l.get(..4).filter(|p| p.eq_ignore_ascii_case("path"))?;
                let rest = l.get(4..)?.trim_start();
                let value = rest.strip_prefix("REG_EXPAND_SZ").or_else(|| rest.strip_prefix("REG_SZ"))?;
                Some(value.trim().to_string())
            })
            .unwrap_or_default()
    }

    /// `%VAR%` references expanded from the current environment.
    fn expand(entry: &str) -> String {
        let mut out = String::new();
        let mut rest = entry;
        while let Some(start) = rest.find('%') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('%') else { break };
            out.push_str(&rest[..start]);
            match std::env::var(&after[..end]) {
                Ok(v) => out.push_str(&v),
                Err(_) => out.push_str(&rest[start..start + end + 2]),
            }
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        out
    }

    fn entries(key: &str) -> Vec<String> {
        reg_path(key).split(';').map(|e| expand(e.trim())).filter(|e| !e.is_empty()).collect()
    }

    /// Absolute folders only: a relative entry (`.`) depends on the folder a
    /// terminal is in, and CheesEnv runs the programs it finds (`--version`).
    fn absolute(entries: Vec<String>) -> impl Iterator<Item = PathBuf> {
        entries.into_iter().map(PathBuf::from).filter(|p| p.is_absolute())
    }

    /// The PATH a new terminal gets: the system `Path`, then the user's.
    pub fn terminal_path() -> Vec<(PathBuf, Scope)> {
        let system = absolute(entries(SYSTEM_KEY)).map(|e| (e, Scope::System));
        let user = absolute(entries(USER_KEY)).map(|e| (e, Scope::User));
        system.chain(user).collect()
    }

    pub fn contains(dir: &Path) -> bool {
        let dir = dir.to_string_lossy();
        entries(USER_KEY).iter().any(|e| same_dir(e, &dir))
    }

    fn is_first(dir: &Path) -> bool {
        let dir = dir.to_string_lossy();
        entries(USER_KEY).first().is_some_and(|e| same_dir(e, &dir))
    }

    /// Rewrites the user `Path` keeping its REG_EXPAND_SZ type (so `%VAR%`
    /// entries keep working), then lets running programs (Explorer, new
    /// terminals) pick it up. Values travel in environment variables, never
    /// pasted into the script.
    fn run(script: &str, dir: &Path) -> AppResult<()> {
        let full = format!(
            "$ErrorActionPreference='Stop'; \
             $k=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment'); \
             $cur=[string]$k.GetValue('Path','',[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); \
             $d=$env:CHEESENV_PATH_DIR.TrimEnd('\\'); \
             $parts=@($cur -split ';' | Where-Object {{ $_ -and ($_.TrimEnd('\\') -ne $d) -and ([Environment]::ExpandEnvironmentVariables($_).TrimEnd('\\') -ne $d) }}); \
             {script} \
             $k.SetValue('Path',($parts -join ';'),[Microsoft.Win32.RegistryValueKind]::ExpandString); \
             [Environment]::SetEnvironmentVariable('CHEESENV_PATH_REFRESH','1','User'); \
             [Environment]::SetEnvironmentVariable('CHEESENV_PATH_REFRESH',$null,'User')"
        );
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &full])
            .env("CHEESENV_PATH_DIR", dir)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| AppError::Spawn(format!("powershell: {e}")))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(AppError::Spawn(format!("PATH update failed: {}", String::from_utf8_lossy(&out.stderr).trim())))
        }
    }

    /// First in the user `Path`: ahead of per-user installs and the Microsoft
    /// Store's `python.exe` alias. (The system `Path` always comes before it.)
    pub fn add(dir: &Path) -> AppResult<()> {
        if is_first(dir) {
            return Ok(());
        }
        run("$parts=@($d)+$parts;", dir)
    }

    pub fn remove(dir: &Path) -> AppResult<()> {
        if !contains(dir) {
            return Ok(());
        }
        run("", dir)
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::Duration;

    use super::{run_with_timeout, Scope};
    use crate::error::AppResult;

    const BEGIN: &str = "# >>> cheesenv >>>";
    const END: &str = "# <<< cheesenv <<<";
    /// Start-up files CheesEnv edits when they exist.
    const RC_FILES: [&str; 6] = [".zshrc", ".zprofile", ".bashrc", ".bash_profile", ".bash_login", ".profile"];

    fn home() -> Option<PathBuf> {
        std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute())
    }

    /// The user's login shell (`zsh`, `bash`, `fish`, …).
    fn shell() -> PathBuf {
        std::env::var_os("SHELL")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
            .unwrap_or_else(|| PathBuf::from("/bin/sh"))
    }

    fn shell_name() -> String {
        shell().file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Start-up files to edit: every one that exists, plus the ones that make
    /// sure each kind of terminal reads the block:
    /// - zsh: `.zshrc` (interactive shells, after macOS's path_helper) and
    ///   `.zprofile` (login shells);
    /// - bash: `.bashrc` (interactive), and on macOS, whose terminals start
    ///   login shells, `.bash_profile` when no login file exists;
    /// - Linux: `.profile` (sh/dash, and graphical sessions that read it).
    fn rc_files(home: &Path) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = RC_FILES.iter().map(|f| home.join(f)).filter(|p| p.is_file()).collect();
        let mut want = |name: &str| {
            let p = home.join(name);
            if !files.contains(&p) {
                files.push(p);
            }
        };
        let macos = cfg!(target_os = "macos");
        let bash_login = [".bash_profile", ".bash_login", ".profile"].iter().any(|f| home.join(f).is_file());
        match shell_name().as_str() {
            // `.zprofile` too: login shells some tools start (`zsh -l -c …`).
            "zsh" => {
                want(".zshrc");
                want(".zprofile");
            }
            "bash" => {
                want(".bashrc");
                if macos && !bash_login {
                    want(".bash_profile");
                }
            }
            _ => {}
        }
        if macos {
            if !home.join(".zshrc").is_file() && !home.join(".bash_profile").is_file() {
                want(".zshrc"); // macOS's default shell
            }
        } else {
            want(".profile");
        }
        files
    }

    fn existing_rc_files(home: &Path) -> Vec<PathBuf> {
        RC_FILES.iter().map(|f| home.join(f)).filter(|p| p.is_file()).collect()
    }

    fn fish_file(home: &Path) -> Option<PathBuf> {
        let conf = home.join(".config").join("fish");
        conf.is_dir().then(|| conf.join("conf.d").join("cheesenv.fish"))
    }

    /// Linux: the graphical session's environment (systemd's environment.d),
    /// so apps started from the desktop (editors, IDEs) find the commands
    /// too after the next login.
    fn session_file(home: &Path) -> Option<PathBuf> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"));
        Some(config.join("environment.d").join("60-cheesenv.conf"))
    }

    /// environment.d has no quoting: only plain folder names are written there.
    fn session_safe(dir: &Path) -> bool {
        dir.to_string_lossy().chars().all(|c| c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | '@'))
    }

    /// The text with any previous CheesEnv block taken out.
    pub(super) fn strip_block(text: &str) -> String {
        let mut out = String::new();
        let mut inside = false;
        for line in text.split_inclusive('\n') {
            match line.trim_end() {
                BEGIN => inside = true,
                END if inside => inside = false,
                _ if !inside => out.push_str(line),
                _ => {}
            }
        }
        out
    }

    /// The CheesEnv blocks of a file.
    fn blocks(text: &str) -> String {
        let mut out = String::new();
        let mut inside = false;
        for line in text.split_inclusive('\n') {
            match line.trim_end() {
                BEGIN => inside = true,
                END if inside => inside = false,
                _ if inside => out.push_str(line),
                _ => {}
            }
        }
        out
    }

    pub(super) fn sh_quote(dir: &Path) -> String {
        let s = dir.to_string_lossy();
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`"))
    }

    /// POSIX sh (bash, zsh, dash): moves `dir` to the front unless it already
    /// is, also after lines that run later (or macOS's path_helper) put
    /// other folders ahead; it is never listed twice, so nested shells do
    /// not make PATH grow. Shell built-ins only.
    pub(super) fn block(dir: &Path) -> String {
        let q = sh_quote(dir);
        format!(
            "{BEGIN}\n\
             # Added by CheesEnv: its commands come first in every terminal.\n\
             case \"${{PATH}}\" in {q}|{q}:*) ;; *)\n\
             \x20 _ce_rest=\"${{PATH}}:\"; PATH={q}\n\
             \x20 while [ -n \"${{_ce_rest}}\" ]; do\n\
             \x20   _ce_dir=\"${{_ce_rest%%:*}}\"; _ce_rest=\"${{_ce_rest#*:}}\"\n\
             \x20   if [ -n \"${{_ce_dir}}\" ] && [ \"${{_ce_dir}}\" != {q} ]; then PATH=\"${{PATH}}:${{_ce_dir}}\"; fi\n\
             \x20 done\n\
             \x20 export PATH; unset _ce_rest _ce_dir ;;\n\
             esac\n\
             {END}\n"
        )
    }

    fn fish_block(dir: &Path) -> String {
        let q = format!("'{}'", dir.to_string_lossy().replace('\\', "\\\\").replace('\'', "\\'"));
        format!(
            "# Added by CheesEnv: its commands come first in every terminal.\n\
             if type -q fish_add_path\n    fish_add_path --path --move {q}\nelse if not contains {q} $PATH\n    set -gx PATH {q} $PATH\nend\n"
        )
    }

    /// Writes through a symlinked start-up file (dotfile managers) and keeps
    /// its permissions (it may hold secrets and be private).
    fn write_rc(file: &Path, bytes: &[u8]) -> AppResult<()> {
        let target = if std::fs::symlink_metadata(file).is_ok_and(|m| m.file_type().is_symlink()) {
            std::fs::canonicalize(file)?
        } else {
            file.to_path_buf()
        };
        let perms = std::fs::metadata(&target).ok().map(|m| m.permissions());
        let tmp = target.with_extension("cheesenv-tmp");
        let _ = std::fs::remove_file(&tmp); // left over by an interrupted write
        let written = (|| {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            // Private until renamed: the file may hold secrets (tokens in ~/.zshrc).
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            match perms {
                Some(p) => std::fs::set_permissions(&tmp, p),
                None => std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o644)),
            }?;
            std::fs::rename(&tmp, &target)
        })();
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }

    pub fn contains(dir: &Path) -> bool {
        let Some(home) = home() else { return false };
        let quoted = sh_quote(dir);
        existing_rc_files(&home)
            .iter()
            .any(|f| std::fs::read_to_string(f).is_ok_and(|t| blocks(&t).contains(&quoted)))
    }

    pub fn add(dir: &Path) -> AppResult<()> {
        let Some(home) = home() else { return Ok(()) };
        // Last in each file, so it comes before what the lines above add (nvm, pyenv, Homebrew…).
        for file in rc_files(&home) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let mut new = strip_block(&text);
            if !new.is_empty() && !new.ends_with('\n') {
                new.push('\n');
            }
            new.push_str(&block(dir));
            if new != text {
                write_rc(&file, new.as_bytes())?;
            }
        }
        if let Some(fish) = fish_file(&home) {
            std::fs::create_dir_all(fish.parent().unwrap_or(&home))?;
            let body = fish_block(dir);
            if std::fs::read_to_string(&fish).ok().as_deref() != Some(body.as_str()) {
                write_rc(&fish, body.as_bytes())?;
            }
        }
        if let Some(session) = session_file(&home) {
            if session_safe(dir) {
                std::fs::create_dir_all(session.parent().unwrap_or(&home))?;
                let body = format!(
                    "# Added by CheesEnv: its commands for apps started from the desktop.\nPATH={}${{PATH:+:$PATH}}\n",
                    dir.display()
                );
                if std::fs::read_to_string(&session).ok().as_deref() != Some(body.as_str()) {
                    write_rc(&session, body.as_bytes())?;
                }
            }
        }
        Ok(())
    }

    pub fn remove(_dir: &Path) -> AppResult<()> {
        let Some(home) = home() else { return Ok(()) };
        for file in existing_rc_files(&home) {
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let new = strip_block(&text);
            if new != text {
                write_rc(&file, new.as_bytes())?;
            }
        }
        for file in [fish_file(&home), session_file(&home)].into_iter().flatten() {
            let _ = std::fs::remove_file(file);
        }
        Ok(())
    }

    const MARK: &str = "__CHEESENV_PATH__";

    /// The PATH of a new terminal: the user's own shell, started as a
    /// terminal starts it (interactive; a login shell on macOS), prints it.
    /// Falls back to this app's PATH.
    pub fn terminal_path() -> Vec<(PathBuf, Scope)> {
        let path = shell_path().unwrap_or_else(|| std::env::var("PATH").unwrap_or_default());
        path.split(':').filter(|e| e.starts_with('/')).map(|e| (PathBuf::from(e), scope_of(e))).collect()
    }

    fn scope_of(entry: &str) -> Scope {
        let system = ["/usr/", "/bin", "/sbin", "/opt/", "/snap/", "/nix/", "/run/", "/Library/", "/System/"];
        if system.iter().any(|p| entry.starts_with(p)) {
            Scope::System
        } else {
            Scope::User
        }
    }

    fn shell_path() -> Option<String> {
        let shell = shell();
        // POSIX shells, fish ("$PATH" joins with ':') and csh all run this line.
        let script = format!("printf '%s%s%s' '{MARK}' \"$PATH\" '{MARK}'");
        let mut cmd = Command::new(&shell);
        cmd.arg("-i");
        if cfg!(target_os = "macos") {
            cmd.arg("-l");
        }
        cmd.arg("-c").arg(script).env("CHEESENV_PATH_PROBE", "1").env("TERM", "dumb");
        // Inside an AppImage, its own folders are on this app's PATH, not the user's.
        if let Some(appdir) = std::env::var_os("APPDIR").map(PathBuf::from).filter(|p| p.is_absolute()) {
            let path = std::env::var("PATH").unwrap_or_default();
            let kept: Vec<&str> = path.split(':').filter(|e| !Path::new(e).starts_with(&appdir)).collect();
            cmd.env("PATH", kept.join(":"));
        }
        let (stdout, _) = run_with_timeout(cmd, Duration::from_secs(10))?;
        let text = String::from_utf8_lossy(&stdout);
        let start = text.find(MARK)? + MARK.len();
        let end = start + text[start..].find(MARK)?;
        Some(text[start..end].to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn block_is_replaced_not_duplicated() {
            let dir = Path::new("/home/a b/CheesEnv/bin");
            let once = format!("alias x=y\n{}", block(dir));
            let twice = format!("{}{}", strip_block(&once), block(dir));
            assert_eq!(once, twice);
            assert_eq!(strip_block(&once), "alias x=y\n");
            assert!(block(Path::new("/x/$HOME")).contains("\\$HOME"));
            assert!(blocks(&once).contains(&sh_quote(dir)));
        }

        #[test]
        fn block_puts_dir_first_exactly_once() {
            let dir = Path::new("/opt/ce bin/bin");
            let script = format!("{}printf %s \"$PATH\"", block(dir));
            for (before, after) in [
                ("/usr/bin:/bin", "/opt/ce bin/bin:/usr/bin:/bin"),
                ("/x:/opt/ce bin/bin:/usr/bin", "/opt/ce bin/bin:/x:/usr/bin"),
                ("/opt/ce bin/bin:/usr/bin:/opt/ce bin/bin", "/opt/ce bin/bin:/usr/bin:/opt/ce bin/bin"),
                ("", "/opt/ce bin/bin"),
            ] {
                let out = Command::new("/bin/sh").arg("-c").arg(&script).env("PATH", before).output().unwrap();
                assert_eq!(String::from_utf8_lossy(&out.stdout), after, "PATH={before}");
            }
        }

        #[test]
        fn older_block_is_recognised() {
            let dir = Path::new("/home/u/CheesEnv/bin");
            let old = format!("{BEGIN}\nexport PATH=\"/home/u/CheesEnv/bin\":\"$PATH\"\n{END}\n");
            assert!(blocks(&old).contains(&sh_quote(dir)));
            assert_eq!(strip_block(&old), "");
        }

        #[test]
        fn plain_folders_only_in_session_file() {
            assert!(session_safe(Path::new("/home/u/CheesEnv/bin")));
            assert!(!session_safe(Path::new("/home/a b/CheesEnv/bin")));
            assert!(!session_safe(Path::new("/home/u/$x/bin")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_without_trailing_separator() {
        assert!(same_dir("/a/bin/", "/a/bin"));
        assert!(!same_dir("/a/bin2", "/a/bin"));
        if cfg!(windows) {
            assert!(same_dir(r"C:\Users\X\CheesEnv\bin\", r"c:\users\x\cheesenv\bin"));
        }
    }

    #[test]
    fn priority_after_adding() {
        let shim = PathBuf::from(if cfg!(windows) { r"C:\u\CheesEnv\bin" } else { "/u/CheesEnv/bin" });
        let dirs = vec![
            (PathBuf::from(if cfg!(windows) { r"C:\Program Files\nodejs" } else { "/usr/bin" }), Scope::System),
            (PathBuf::from(if cfg!(windows) { r"C:\u\AppData\Local\Microsoft\WindowsApps" } else { "/u/.local/bin" }), Scope::User),
        ];
        let p = priority_after_add(&dirs, &shim);
        // Only Windows' system PATH stays ahead of CheesEnv's folder.
        assert_eq!(p, if cfg!(windows) { vec![true, false] } else { vec![false, false] });
    }
}
