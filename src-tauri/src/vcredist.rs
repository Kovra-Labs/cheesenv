//! Microsoft Visual C++ Redistributable (2015–2022, x64). Windows builds of
//! PHP, Apache and MySQL link against it; without it their programs fail to
//! start ("VCRUNTIME140.dll was not found"). Other platforms never need it.

/// Whether a recent enough runtime is installed (always true off Windows).
pub fn installed() -> bool {
    imp::installed()
}

#[cfg(not(windows))]
mod imp {
    pub fn installed() -> bool {
        true
    }
}

#[cfg(windows)]
pub use imp::install;

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    use crate::error::{AppError, AppResult};
    use crate::paths::Layout;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// Microsoft's permanent link to the latest x64 installer.
    const URL: &str = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
    const KEY: &str = r"HKLM\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64";
    /// Builds made with Visual Studio 2022 (PHP `vs17`, Apache `VS18`) need 14.30+.
    const MIN_MINOR: u32 = 30;
    const MAX_BYTES: usize = 64 * 1024 * 1024;

    /// `(Installed, Minor)` from the runtime's registry key, if present.
    fn registry() -> Option<(bool, u32)> {
        let out = Command::new("reg.exe")
            .args(["query", KEY, "/reg:64"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let dword = |name: &str| {
            text.lines().find_map(|l| {
                let mut it = l.split_whitespace();
                (it.next()? == name && it.next()? == "REG_DWORD")
                    .then(|| u32::from_str_radix(it.next()?.trim_start_matches("0x"), 16).ok())
                    .flatten()
            })
        };
        Some((dword("Installed") == Some(1), dword("Minor").unwrap_or(0)))
    }

    pub fn installed() -> bool {
        match registry() {
            Some((on, minor)) => on && minor >= MIN_MINOR,
            // No key (e.g. runtime copied by another installer): trust the DLLs.
            None => {
                let sys = std::env::var_os("SystemRoot").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
                ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"]
                    .iter()
                    .all(|dll| sys.join("System32").join(dll).is_file())
            }
        }
    }

    /// Only an installer carrying a valid Microsoft Authenticode signature is run.
    fn signed_by_microsoft(file: &Path) -> bool {
        let script = "$s=Get-AuthenticodeSignature -LiteralPath $env:CHEESENV_VC_FILE; \
                      if ($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -match 'O=Microsoft Corporation') { exit 0 } else { exit 1 }";
        Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("CHEESENV_VC_FILE", file)
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Downloads Microsoft's installer, checks its signature, and runs it with
    /// administrator rights (one UAC prompt, then it installs silently).
    pub async fn install(client: &reqwest::Client, layout: &Layout) -> AppResult<()> {
        let resp = client.get(URL).send().await?.error_for_status()?;
        let host = resp.url().host_str().unwrap_or_default().to_ascii_lowercase();
        if resp.url().scheme() != "https" || !(host == "microsoft.com" || host.ends_with(".microsoft.com")) {
            return Err(AppError::Network(format!("unexpected download host {host}")));
        }
        let bytes = resp.bytes().await?;
        if bytes.len() > MAX_BYTES {
            return Err(AppError::Network("installer too large".into()));
        }
        let dir = layout.downloads();
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("vc_redist.x64.exe");
        std::fs::write(&file, &bytes)?;

        let check = file.clone();
        let signed = tokio::task::spawn_blocking(move || signed_by_microsoft(&check))
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        if !signed {
            let _ = std::fs::remove_file(&file);
            return Err(AppError::Signature("vc_redist.x64.exe is not signed by Microsoft".into()));
        }
        let args = ["/install", "/quiet", "/norestart"].map(String::from);
        // 3010: installed, restart pending; 1638: a newer version is already installed.
        let result = crate::admin::run_installer_elevated(&file, &args, &[3010, 1638]).await;
        let _ = std::fs::remove_file(&file);
        result
    }
}
