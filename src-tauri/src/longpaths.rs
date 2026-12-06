//! Windows long path support. Some modules (pgAdmin) install files whose full
//! path exceeds the classic 260-character limit; Windows refuses to create
//! them unless `LongPathsEnabled` is set, as Python's own installer offers.
//! Other platforms have no such limit.

/// Whether long paths work (always true off Windows).
pub fn enabled() -> bool {
    imp::enabled()
}

#[cfg(not(windows))]
mod imp {
    pub fn enabled() -> bool {
        true
    }
}

#[cfg(windows)]
pub use imp::enable;

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use crate::error::AppResult;

    const KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn reg_exe() -> std::path::PathBuf {
        let root = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
        root.join("System32").join("reg.exe")
    }

    pub fn enabled() -> bool {
        let Ok(out) = Command::new(reg_exe())
            .args(["query", KEY, "/v", "LongPathsEnabled", "/reg:64"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return false;
        };
        String::from_utf8_lossy(&out.stdout).lines().any(|l| {
            let mut it = l.split_whitespace();
            it.next() == Some("LongPathsEnabled") && it.next() == Some("REG_DWORD") && it.next() == Some("0x1")
        })
    }

    /// Turns long path support on (one UAC prompt). Applies to programs
    /// started afterwards, so the next install can use it.
    pub async fn enable() -> AppResult<()> {
        let args = ["add", KEY, "/v", "LongPathsEnabled", "/t", "REG_DWORD", "/d", "1", "/f", "/reg:64"].map(String::from);
        crate::admin::run_program_elevated(&reg_exe(), &args, &[]).await
    }
}
