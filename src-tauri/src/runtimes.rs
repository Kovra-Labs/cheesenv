//! Default runtime versions (Node.js, Python, …). The command-line tools of the
//! default version are exposed as shims in `<data>/bin`, the one folder users
//! add to their PATH. Every program can run them, not only a shell:
//! symlinks on Unix; on Windows (symlinks there need admin rights or
//! developer mode) a small `.exe` launcher (`shim/main.rs`) next to a
//! `<cmd>.shim` file naming the program, or a `.cmd` launcher when the
//! program is itself a batch file (npm, npx, composer), as Node.js's own
//! installer does.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::modules::InstalledModule;
use crate::paths::Layout;

/// Release line a project chooses: the major for Node.js (`24`), else
/// major.minor (`8.3`, `3.14`).
pub fn line(name: &str, version: &str) -> String {
    let parts = if name == "node" { 1 } else { 2 };
    version.split('.').take(parts).collect::<Vec<_>>().join(".")
}

/// The file a shell finds for `cmd` (tests read it).
#[cfg(test)]
fn shim_path(dir: &Path, cmd: &str) -> PathBuf {
    if cfg!(windows) {
        [dir.join(format!("{cmd}.shim")), dir.join(format!("{cmd}.cmd"))]
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| dir.join(format!("{cmd}.cmd")))
    } else {
        dir.join(cmd)
    }
}

/// Rewrites the shims of every default runtime, so those made by an older
/// version (Windows `.cmd` launchers) use the current kind. Run at start.
pub fn refresh(layout: &Layout, defaults: &BTreeMap<String, String>) {
    #[cfg(windows)]
    win::clean_replaced(&layout.shim_dir());
    for (name, version) in defaults {
        let result = crate::modules::load_installed(layout, name, version).and_then(|m| activate(layout, &m));
        if let Err(e) = result {
            eprintln!("[cheesenv] shims of {name}@{version}: {e}");
        }
    }
}

/// Points every shim of `m` at its tools. Shims already owned by another
/// version of the same runtime are simply replaced.
pub fn activate(layout: &Layout, m: &InstalledModule) -> AppResult<()> {
    if m.shims.is_empty() {
        return Err(AppError::InvalidInput("not a runtime".into()));
    }
    let module_dir = layout.module_dir(&m.name, &m.version);
    // Check every target first so a broken module never half-replaces the default.
    let links: Vec<(String, PathBuf)> = m
        .shims
        .iter()
        .map(|(cmd, rel)| {
            let target = module_dir.join(rel);
            if target.exists() {
                Ok((cmd.clone(), target))
            } else {
                Err(AppError::NotFound(format!("{}/{rel}", m.name)))
            }
        })
        .collect::<AppResult<_>>()?;
    let dir = layout.shim_dir();
    std::fs::create_dir_all(&dir)?;
    for (cmd, target) in links {
        write_shim(&dir, &cmd, &target)?;
    }
    Ok(())
}

/// Removes the shims that still point into `m` (another version may own them now).
pub fn deactivate(layout: &Layout, m: &InstalledModule) -> AppResult<()> {
    let module_dir = layout.module_dir(&m.name, &m.version);
    let dir = layout.shim_dir();
    for cmd in m.shims.keys() {
        remove_shim_into(&dir, cmd, &module_dir)?;
    }
    Ok(())
}

#[cfg(unix)]
fn write_shim(dir: &Path, cmd: &str, target: &Path) -> AppResult<()> {
    let shim = dir.join(cmd);
    if std::fs::symlink_metadata(&shim).is_ok() {
        std::fs::remove_file(&shim)?;
    }
    std::os::unix::fs::symlink(target, shim)?;
    Ok(())
}

#[cfg(unix)]
fn remove_shim_into(dir: &Path, cmd: &str, module_dir: &Path) -> AppResult<()> {
    let shim = dir.join(cmd);
    if std::fs::read_link(&shim).is_ok_and(|t| t.starts_with(module_dir)) {
        std::fs::remove_file(&shim)?;
    }
    Ok(())
}

#[cfg(windows)]
fn write_shim(dir: &Path, cmd: &str, target: &Path) -> AppResult<()> {
    let is_exe = target.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    let (exe, conf, bat) = win::files(dir, cmd);
    if is_exe {
        crate::paths::write_atomic(&conf, format!("{}\r\n", target.display()).as_bytes())?;
        win::write_launcher(&exe)?;
        win::remove(&bat)?;
    } else {
        let target = target.to_string_lossy();
        // The path is pasted into a batch file: refuse anything cmd.exe would expand.
        if target.contains(['"', '%', '\r', '\n']) {
            return Err(AppError::InvalidInput("data_dir".into()));
        }
        crate::paths::write_atomic(&bat, format!("@\"{target}\" %*\r\n").as_bytes())?;
        win::remove(&exe)?;
        win::remove(&conf)?;
    }
    Ok(())
}

#[cfg(windows)]
fn remove_shim_into(dir: &Path, cmd: &str, module_dir: &Path) -> AppResult<()> {
    let (exe, conf, bat) = win::files(dir, cmd);
    let inside = |file: &Path, prefix: String| std::fs::read_to_string(file).is_ok_and(|s| s.contains(&prefix));
    let sep = std::path::MAIN_SEPARATOR;
    if inside(&conf, format!("{}{sep}", module_dir.display())) {
        win::remove(&exe)?;
        win::remove(&conf)?;
    }
    if inside(&bat, format!("\"{}{sep}", module_dir.display())) {
        win::remove(&bat)?;
    }
    Ok(())
}

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};

    use crate::error::AppResult;

    /// The launcher built by `build.rs` from `shim/main.rs`.
    static LAUNCHER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shim.exe"));
    /// A launcher still running while it was replaced (see `write_launcher`).
    const REPLACED: &str = "old-launcher";

    /// `<cmd>.exe`, `<cmd>.shim`, `<cmd>.cmd`.
    pub fn files(dir: &Path, cmd: &str) -> (PathBuf, PathBuf, PathBuf) {
        let f = |ext: &str| dir.join(format!("{cmd}.{ext}"));
        (f("exe"), f("shim"), f("cmd"))
    }

    pub fn remove(file: &Path) -> AppResult<()> {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Writes the launcher unless it is already current. Windows cannot
    /// overwrite a program that is running (a `git` in another terminal), but
    /// can rename it: the old copy is moved aside and deleted at next start.
    pub fn write_launcher(exe: &Path) -> AppResult<()> {
        if std::fs::read(exe).is_ok_and(|b| b == LAUNCHER) {
            return Ok(());
        }
        let tmp = exe.with_extension("exe-new");
        std::fs::write(&tmp, LAUNCHER)?;
        if std::fs::rename(&tmp, exe).is_ok() {
            return Ok(());
        }
        let aside = exe.with_extension(format!("{}-{}", REPLACED, crate::paths::unix_now()));
        let moved = std::fs::rename(exe, &aside).and_then(|()| std::fs::rename(&tmp, exe));
        if let Err(e) = moved {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }

    /// Deletes launchers moved aside by `write_launcher` (no longer running).
    pub fn clean_replaced(dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().contains(&format!(".{REPLACED}-")) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn runtime(layout: &Layout, version: &str) -> InstalledModule {
        let m = InstalledModule {
            name: "node".into(),
            version: version.into(),
            category: "runtime".into(),
            bin_dir: "bin".into(),
            service: None,
            config_templates: BTreeMap::new(),
            panel: None,
            shims: BTreeMap::from([("node".into(), "bin/node".into()), ("npm".into(), "bin/npm".into())]),
            installed_at: 0,
        };
        let bin = layout.module_dir("node", version).join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("node"), version).unwrap();
        std::fs::write(bin.join("npm"), version).unwrap();
        m
    }

    /// On Unix this follows the symlink, so it returns the target's content.
    fn shim_content(layout: &Layout, cmd: &str) -> Option<String> {
        std::fs::read_to_string(shim_path(&layout.shim_dir(), cmd)).ok()
    }

    #[test]
    fn release_lines() {
        assert_eq!(line("node", "24.22.3"), "24");
        assert_eq!(line("php", "8.3.32"), "8.3");
        assert_eq!(line("python", "3.14.10"), "3.14");
    }

    #[test]
    fn switch_and_remove_default() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = Layout::new(tmp.path().to_path_buf());
        let (old, new) = (runtime(&layout, "24.0.0"), runtime(&layout, "26.0.0"));

        activate(&layout, &old).unwrap();
        if cfg!(unix) {
            assert_eq!(shim_content(&layout, "node").as_deref(), Some("24.0.0"));
        }
        // Switching: the new version takes over; deactivating the old one must not remove it.
        activate(&layout, &new).unwrap();
        deactivate(&layout, &old).unwrap();
        assert!(shim_content(&layout, "npm").is_some());
        if cfg!(unix) {
            assert_eq!(shim_content(&layout, "node").as_deref(), Some("26.0.0"));
        }

        deactivate(&layout, &new).unwrap();
        assert!(shim_content(&layout, "node").is_none());
    }

    /// Windows: an `.exe` program gets the launcher, which runs it with the
    /// arguments exactly as given and returns its exit code; switching to a
    /// `.cmd` program replaces it with a `.cmd` launcher.
    #[cfg(windows)]
    #[test]
    fn windows_launcher_runs_the_program() {
        use std::os::windows::process::CommandExt;
        let tmp = tempfile::tempdir().unwrap();
        let layout = Layout::new(tmp.path().to_path_buf());
        let bin = layout.module_dir("tool", "1.0.0");
        std::fs::create_dir_all(&bin).unwrap();
        let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap().join("System32");
        std::fs::copy(system.join("cmd.exe"), bin.join("tool.exe")).unwrap();
        std::fs::write(bin.join("tool.cmd"), "@echo batch\r\n").unwrap();
        let mut m = InstalledModule {
            name: "tool".into(),
            version: "1.0.0".into(),
            category: "tools".into(),
            bin_dir: String::new(),
            service: None,
            config_templates: BTreeMap::new(),
            panel: None,
            shims: BTreeMap::from([("tool".into(), "tool.exe".into())]),
            installed_at: 0,
        };
        activate(&layout, &m).unwrap();
        // Again: an up-to-date launcher is left as it is.
        activate(&layout, &m).unwrap();
        let dir = layout.shim_dir();
        let launcher = dir.join("tool.exe");
        assert!(launcher.is_file() && dir.join("tool.shim").is_file() && !dir.join("tool.cmd").exists());

        let out = std::process::Command::new(&launcher)
            .raw_arg(r#"/d /c echo "a  b" & exit 7"#)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(7));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), r#""a  b""#);

        m.shims.insert("tool".into(), "tool.cmd".into());
        activate(&layout, &m).unwrap();
        assert!(dir.join("tool.cmd").is_file() && !launcher.exists() && !dir.join("tool.shim").exists());
        deactivate(&layout, &m).unwrap();
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none(), "nothing left in bin");
    }

    #[test]
    fn missing_tool_leaves_shims_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = Layout::new(tmp.path().to_path_buf());
        let good = runtime(&layout, "24.0.0");
        activate(&layout, &good).unwrap();
        let mut broken = runtime(&layout, "26.0.0");
        broken.shims.insert("corepack".into(), "bin/corepack".into());
        assert!(activate(&layout, &broken).is_err());
        assert!(shim_content(&layout, "node").is_some());
        if cfg!(unix) {
            assert_eq!(shim_content(&layout, "node").as_deref(), Some("24.0.0"));
        }
    }
}
