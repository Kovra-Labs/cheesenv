//! Code editors a project can be opened in. They are found on this computer
//! (command on PATH, or an app bundle on macOS); nothing is configured by hand.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use crate::error::{AppError, AppResult};

struct Known {
    id: &'static str,
    name: &'static str,
    /// Command-line launchers, preferred first (distributions name some differently).
    commands: &'static [&'static str],
    /// macOS app bundles, preferred first.
    mac_apps: &'static [&'static str],
}

/// In the order "automatic" picks from.
const KNOWN: &[Known] = &[
    Known { id: "vscode", name: "Visual Studio Code", commands: &["code"], mac_apps: &["Visual Studio Code.app"] },
    Known { id: "cursor", name: "Cursor", commands: &["cursor"], mac_apps: &["Cursor.app"] },
    Known { id: "windsurf", name: "Windsurf", commands: &["windsurf"], mac_apps: &["Windsurf.app"] },
    Known { id: "vscodium", name: "VSCodium", commands: &["codium"], mac_apps: &["VSCodium.app"] },
    Known { id: "zed", name: "Zed", commands: &["zed", "zeditor", "zedit"], mac_apps: &["Zed.app"] },
    Known { id: "sublime", name: "Sublime Text", commands: &["subl"], mac_apps: &["Sublime Text.app"] },
    Known { id: "phpstorm", name: "PhpStorm", commands: &["phpstorm"], mac_apps: &["PhpStorm.app"] },
    Known { id: "webstorm", name: "WebStorm", commands: &["webstorm"], mac_apps: &["WebStorm.app"] },
    Known {
        id: "pycharm",
        name: "PyCharm",
        commands: &["pycharm", "pycharm-professional", "pycharm-community"],
        mac_apps: &["PyCharm.app", "PyCharm CE.app"],
    },
    Known {
        id: "idea",
        name: "IntelliJ IDEA",
        commands: &["idea", "intellij-idea-ultimate", "intellij-idea-community"],
        mac_apps: &["IntelliJ IDEA.app", "IntelliJ IDEA CE.app"],
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct Editor {
    pub id: &'static str,
    pub name: &'static str,
    #[serde(skip)]
    launcher: Launcher,
}

#[derive(Debug, Clone, PartialEq)]
enum Launcher {
    Command(PathBuf),
    MacApp(PathBuf),
}

pub fn is_known(id: &str) -> bool {
    KNOWN.iter().any(|k| k.id == id)
}

/// Editors installed on this computer, in `KNOWN` order.
pub fn detect() -> Vec<Editor> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let dirs = search_dirs(home.as_deref());
    let app_dirs: Vec<PathBuf> = if cfg!(target_os = "macos") {
        std::iter::once(PathBuf::from("/Applications")).chain(home.map(|h| h.join("Applications"))).collect()
    } else {
        Vec::new()
    };
    KNOWN
        .iter()
        .filter_map(|k| {
            let app = app_dirs.iter().flat_map(|d| k.mac_apps.iter().map(move |a| d.join(a))).find(|p| p.is_dir());
            let launcher = app.map(Launcher::MacApp).or_else(|| k.commands.iter().find_map(|c| find_command(c, &dirs)).map(Launcher::Command))?;
            Some(Editor { id: k.id, name: k.name, launcher })
        })
        .collect()
}

/// The editor chosen in settings (`""`: automatic), else the first one found.
pub fn resolve(preferred: &str) -> Option<Editor> {
    pick(detect(), preferred)
}

fn pick(mut found: Vec<Editor>, preferred: &str) -> Option<Editor> {
    let i = found.iter().position(|e| e.id == preferred).unwrap_or(0);
    (i < found.len()).then(|| found.swap_remove(i))
}

impl Editor {
    /// Opens `dir` (an absolute path, so it can never be read as an option).
    pub fn open(&self, dir: &Path) -> AppResult<()> {
        let mut cmd = match &self.launcher {
            Launcher::Command(exe) => Command::new(exe),
            Launcher::MacApp(app) => {
                let mut c = Command::new("/usr/bin/open");
                c.arg("-a").arg(app);
                c
            }
        };
        cmd.arg(dir).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW (code.cmd would flash a console)
        }
        let mut child = cmd.spawn().map_err(|e| AppError::Spawn(format!("{}: {e}", self.id)))?;
        // Launchers usually hand off to a running editor and exit: reap them.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

/// PATH plus the usual install folders: apps started from the desktop or
/// Finder may get a shorter PATH than a terminal.
fn search_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(windows) {
        for (var, sub) in [
            ("LOCALAPPDATA", r"Programs\Microsoft VS Code\bin"),
            ("ProgramFiles", r"Microsoft VS Code\bin"),
            ("ProgramFiles", "Sublime Text"),
        ] {
            if let Some(base) = std::env::var_os(var) {
                dirs.push(PathBuf::from(base).join(sub));
            }
        }
    } else if cfg!(target_os = "macos") {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    } else {
        dirs.extend(["/usr/local/bin", "/usr/bin", "/snap/bin"].map(PathBuf::from));
        if let Some(h) = home {
            dirs.push(h.join(".local/bin"));
            dirs.push(h.join(".local/share/JetBrains/Toolbox/scripts"));
        }
    }
    dirs
}

/// Relative PATH entries are skipped: they would resolve against CheesEnv's
/// own working folder.
fn find_command(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let names: Vec<String> =
        if cfg!(windows) { ["exe", "cmd", "bat"].iter().map(|ext| format!("{name}.{ext}")).collect() } else { vec![name.to_string()] };
    dirs.iter()
        .filter(|d| d.is_absolute())
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| is_executable(p))
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(id: &'static str) -> Editor {
        Editor { id, name: id, launcher: Launcher::Command(PathBuf::from("/x")) }
    }

    #[test]
    fn pick_prefers_setting_then_first_found() {
        let found = || vec![editor("vscode"), editor("zed")];
        assert_eq!(pick(found(), "zed").unwrap().id, "zed");
        assert_eq!(pick(found(), "").unwrap().id, "vscode");
        assert_eq!(pick(found(), "sublime").unwrap().id, "vscode", "uninstalled choice falls back");
        assert!(pick(Vec::new(), "zed").is_none());
    }

    #[test]
    fn known_ids_are_unique() {
        let mut ids: Vec<_> = KNOWN.iter().map(|k| k.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), KNOWN.len());
        assert!(is_known("vscode") && !is_known("") && !is_known("notepad"));
    }

    #[cfg(unix)]
    #[test]
    fn finds_only_executables_in_absolute_dirs() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("code");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        std::fs::write(tmp.path().join("subl"), "").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dirs = [PathBuf::from("relative"), tmp.path().to_path_buf()];
        assert_eq!(find_command("code", &dirs), Some(exe));
        assert_eq!(find_command("subl", &dirs), None, "not executable");
        assert_eq!(find_command("code", &[PathBuf::from(".")]), None, "relative dir");
    }
}
