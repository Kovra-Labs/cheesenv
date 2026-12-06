//! Puts CheesEnv's command folder (`<data>/bin`, the runtimes' shims) on the
//! user's own PATH, so tools work in any terminal, not only the built-in one.
//! Windows: the per-user `Path` value in HKCU\Environment (no admin rights).
//! macOS/Linux: a marked block in the shell start-up files.

use std::path::Path;

use crate::error::{AppError, AppResult};

/// Whether `dir` is on the user's persistent PATH.
pub fn contains(dir: &Path) -> bool {
    imp::contains(dir)
}

/// Adds `dir` in front of the user's persistent PATH (no-op when present).
pub fn add(dir: &Path) -> AppResult<()> {
    let text = dir.to_string_lossy();
    if text.is_empty() || text.contains(['\r', '\n', '\0']) || (cfg!(windows) && text.contains(';')) {
        return Err(AppError::InvalidInput("data_dir".into()));
    }
    imp::add(dir)
}

/// Removes `dir` from the user's persistent PATH.
pub fn remove(dir: &Path) -> AppResult<()> {
    imp::remove(dir)
}

/// Paths compare without a trailing separator (and case-insensitively on Windows).
#[cfg_attr(not(windows), allow(dead_code))]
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
    use std::path::Path;
    use std::process::Command;

    use super::same_dir;
    use crate::error::{AppError, AppResult};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// The raw (unexpanded) user `Path`, read with `reg.exe` (fast, no PowerShell).
    fn user_path() -> String {
        let out = Command::new("reg.exe")
            .args(["query", r"HKCU\Environment", "/v", "Path"])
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

    pub fn contains(dir: &Path) -> bool {
        let dir = dir.to_string_lossy();
        user_path().split(';').any(|e| same_dir(e, &dir) || same_dir(&expand(e), &dir))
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
             $parts=@($cur -split ';' | Where-Object {{ $_ -and ($_.TrimEnd('\\') -ne $d) }}); \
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

    pub fn add(dir: &Path) -> AppResult<()> {
        if contains(dir) {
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

    use crate::error::AppResult;
    use crate::paths::write_atomic;

    const BEGIN: &str = "# >>> cheesenv >>>";
    const END: &str = "# <<< cheesenv <<<";

    fn home() -> Option<PathBuf> {
        std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute())
    }

    /// Start-up files to edit: the ones that exist, else the shell's usual one.
    fn rc_files(home: &Path) -> Vec<PathBuf> {
        let existing: Vec<PathBuf> = [".zshrc", ".bashrc", ".bash_profile", ".profile"]
            .iter()
            .map(|f| home.join(f))
            .filter(|p| p.is_file())
            .collect();
        if !existing.is_empty() {
            return existing;
        }
        vec![home.join(if cfg!(target_os = "macos") { ".zshrc" } else { ".profile" })]
    }

    fn fish_file(home: &Path) -> Option<PathBuf> {
        let conf = home.join(".config").join("fish");
        conf.is_dir().then(|| conf.join("conf.d").join("cheesenv.fish"))
    }

    /// The text with any previous CheesEnv block taken out.
    fn strip_block(text: &str) -> String {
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

    fn sh_quote(dir: &Path) -> String {
        let s = dir.to_string_lossy();
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$").replace('`', "\\`"))
    }

    fn block(dir: &Path) -> String {
        format!("{BEGIN}\nexport PATH={}:\"$PATH\"\n{END}\n", sh_quote(dir))
    }

    pub fn contains(dir: &Path) -> bool {
        let Some(home) = home() else { return false };
        let wanted = block(dir);
        rc_files(&home)
            .iter()
            .any(|f| std::fs::read_to_string(f).is_ok_and(|t| t.contains(&wanted)))
    }

    pub fn add(dir: &Path) -> AppResult<()> {
        let Some(home) = home() else { return Ok(()) };
        for file in rc_files(&home) {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let mut new = strip_block(&text);
            if !new.is_empty() && !new.ends_with('\n') {
                new.push('\n');
            }
            new.push_str(&block(dir));
            if new != text {
                write_atomic(&file, new.as_bytes())?;
            }
        }
        if let Some(fish) = fish_file(&home) {
            std::fs::create_dir_all(fish.parent().unwrap_or(&home))?;
            let quoted = format!("'{}'", dir.to_string_lossy().replace('\\', "\\\\").replace('\'', "\\'"));
            write_atomic(&fish, format!("fish_add_path --path --move {quoted}\n").as_bytes())?;
        }
        Ok(())
    }

    pub fn remove(_dir: &Path) -> AppResult<()> {
        let Some(home) = home() else { return Ok(()) };
        for file in rc_files(&home) {
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let new = strip_block(&text);
            if new != text {
                write_atomic(&file, new.as_bytes())?;
            }
        }
        if let Some(fish) = fish_file(&home) {
            let _ = std::fs::remove_file(fish);
        }
        Ok(())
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
}
