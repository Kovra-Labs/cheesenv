use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::paths::{parse_service_id, write_atomic};
use crate::projects::Kind;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct ServiceSettings {
    pub port: Option<u16>,
    pub autostart: bool,
}

/// How a project is served (see `projects::Kind`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct ProjectSettings {
    /// `None`: detected from its files.
    pub kind: Option<Kind>,
    /// Release line of its runtime (`8.3`, `24`, `3.14`); `None`: the default version.
    pub runtime: Option<String>,
    /// Port its own server listens on (Node.js, Python).
    pub port: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub language: String,
    pub theme: String,
    /// Accent colour of the interface (see `ACCENTS`).
    pub accent: String,
    pub data_dir: PathBuf,
    pub auto_restart: bool,
    /// Check GitHub Releases for a new app version at startup.
    pub check_updates: bool,
    /// Start CheesEnv (hidden in the tray) when the user logs in.
    pub launch_at_login: bool,
    /// Code editor for projects (see `editors`); empty: the first one found.
    pub editor: String,
    /// Terminal shortcuts changed from their defaults (see `TERMINAL_ACTIONS`):
    /// action → `Ctrl+Shift+KeyC` (a `KeyboardEvent.code`), or empty for none.
    pub terminal_keys: BTreeMap<String, String>,
    pub services: BTreeMap<String, ServiceSettings>,
    /// Default version per runtime module (e.g. `node` → `26.13.1`).
    pub runtimes: BTreeMap<String, String>,
    /// Modules whose commands the user keeps from an install outside CheesEnv
    /// (asked when adding them to PATH finds one).
    pub system_tools: BTreeSet<String>,
    /// Kind, runtime version and app port per project folder.
    pub projects: BTreeMap<String, ProjectSettings>,
    /// Older settings: PHP release line per project, moved into `projects` on load.
    #[serde(skip_serializing)]
    pub project_php: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "id".into(),
            theme: "system".into(),
            accent: ACCENTS[0].into(),
            data_dir: default_data_dir(),
            auto_restart: true,
            check_updates: true,
            launch_at_login: false,
            editor: String::new(),
            terminal_keys: BTreeMap::new(),
            services: BTreeMap::new(),
            runtimes: BTreeMap::new(),
            system_tools: BTreeSet::new(),
            projects: BTreeMap::new(),
            project_php: BTreeMap::new(),
        }
    }
}

/// Terminal actions with a configurable shortcut (defaults live in the UI).
pub const TERMINAL_ACTIONS: [&str; 7] = ["copy", "paste", "newTab", "closeTab", "nextTab", "prevTab", "clear"];

/// `[Ctrl+][Alt+][Shift+][Meta+]<code>` in that order, with Ctrl, Alt or Meta,
/// so plain typing never triggers a shortcut. Empty means "no shortcut".
fn is_valid_shortcut(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    let mut parts: Vec<&str> = s.split('+').collect();
    let Some(code) = parts.pop() else { return false };
    let code_ok = (1..=24).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric());
    let mods = ["Ctrl", "Alt", "Shift", "Meta"];
    let ordered = parts.windows(2).all(|w| mods.iter().position(|m| *m == w[0]) < mods.iter().position(|m| *m == w[1]));
    let known = parts.iter().all(|p| mods.contains(p));
    code_ok && known && ordered && parts.iter().any(|p| *p != "Shift")
}

/// Accent colours the interface ships styles for; the first is the default.
pub const ACCENTS: [&str; 4] = ["cheese", "blue", "teal", "violet"];

fn default_data_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CheesEnv")
}

/// Partial update sent by the settings page.
#[derive(Debug, Deserialize)]
pub struct SettingsUpdate {
    pub language: Option<String>,
    pub theme: Option<String>,
    pub accent: Option<String>,
    pub data_dir: Option<PathBuf>,
    pub auto_restart: Option<bool>,
    pub check_updates: Option<bool>,
    pub launch_at_login: Option<bool>,
    pub editor: Option<String>,
    /// Replaces every changed shortcut at once.
    pub terminal_keys: Option<BTreeMap<String, String>>,
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        let mut s: Self = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                eprintln!("[cheesenv] settings unreadable, using defaults: {e}");
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        s.migrate();
        s
    }

    /// Moves the per-project PHP lines of older versions into `projects`.
    fn migrate(&mut self) {
        for (name, line) in std::mem::take(&mut self.project_php) {
            let p = self.projects.entry(name).or_default();
            p.kind.get_or_insert(Kind::Php);
            p.runtime.get_or_insert(line);
        }
    }

    pub fn save(&self, path: &Path) -> AppResult<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn apply(&mut self, u: SettingsUpdate) -> AppResult<()> {
        if let Some(lang) = u.language {
            if !matches!(lang.as_str(), "id" | "en") {
                return Err(AppError::InvalidInput("language".into()));
            }
            self.language = lang;
        }
        if let Some(theme) = u.theme {
            if !matches!(theme.as_str(), "system" | "light" | "dark") {
                return Err(AppError::InvalidInput("theme".into()));
            }
            self.theme = theme;
        }
        if let Some(accent) = u.accent {
            if !ACCENTS.contains(&accent.as_str()) {
                return Err(AppError::InvalidInput("accent".into()));
            }
            self.accent = accent;
        }
        if let Some(dir) = u.data_dir {
            if !dir.is_absolute() {
                return Err(AppError::InvalidInput("data_dir".into()));
            }
            self.data_dir = dir;
        }
        if let Some(v) = u.auto_restart {
            self.auto_restart = v;
        }
        if let Some(v) = u.check_updates {
            self.check_updates = v;
        }
        if let Some(v) = u.launch_at_login {
            self.launch_at_login = v;
        }
        if let Some(keys) = u.terminal_keys {
            let valid = keys.len() <= TERMINAL_ACTIONS.len()
                && keys.iter().all(|(action, key)| TERMINAL_ACTIONS.contains(&action.as_str()) && is_valid_shortcut(key));
            if !valid {
                return Err(AppError::InvalidInput("terminal_keys".into()));
            }
            self.terminal_keys = keys;
        }
        if let Some(editor) = u.editor {
            if !(editor.is_empty() || crate::editors::is_known(&editor)) {
                return Err(AppError::InvalidInput("editor".into()));
            }
            self.editor = editor;
        }
        Ok(())
    }

    pub fn service(&self, id: &str) -> ServiceSettings {
        self.services.get(id).cloned().unwrap_or_default()
    }

    pub fn set_service(&mut self, id: &str, s: ServiceSettings) -> AppResult<()> {
        parse_service_id(id)?;
        if s == ServiceSettings::default() {
            self.services.remove(id);
        } else {
            self.services.insert(id.to_string(), s);
        }
        Ok(())
    }
}

/// Remote URLs must be HTTPS; plain HTTP is only accepted for loopback
/// (local registry development). Integrity still relies on minisign/SHA-256.
pub fn validate_remote_url(url: &str) -> AppResult<()> {
    let ok = if let Some(rest) = url.strip_prefix("https://") {
        !rest.is_empty()
    } else if let Some(rest) = url.strip_prefix("http://") {
        let host = rest.split(['/', ':']).next().unwrap_or("");
        rest.starts_with("[::1]") || matches!(host, "127.0.0.1" | "localhost")
    } else {
        false
    };
    let ok = ok && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(())
        .ok_or_else(|| AppError::InvalidInput("url".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_rules() {
        assert!(validate_remote_url(crate::registry::REGISTRY_URL).is_ok(), "built-in registry URL");
        assert!(validate_remote_url("http://127.0.0.1:8000").is_ok());
        assert!(validate_remote_url("http://localhost/reg").is_ok());
        assert!(validate_remote_url("http://example.com").is_err());
        assert!(validate_remote_url("http://localhost.evil.com").is_err());
        assert!(validate_remote_url("file:///etc").is_err());
        assert!(validate_remote_url("https://a b").is_err());
    }

    #[test]
    fn old_registry_url_setting_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, r#"{"language":"en","registry_url":"https://evil.example"}"#).unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.language, "en", "rest of the file still loads");
        s.save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("registry_url"));
    }

    #[test]
    fn per_project_php_moves_into_projects() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, r#"{"project_php":{"toko":"8.3"},"projects":{"api":{"kind":"node","port":3000}}}"#).unwrap();
        let s = Settings::load(&path);
        assert_eq!(s.projects["toko"], ProjectSettings { kind: Some(Kind::Php), runtime: Some("8.3".into()), port: None });
        assert_eq!(s.projects["api"].port, Some(3000));
        assert!(s.project_php.is_empty());
        s.save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("project_php"));
        assert_eq!(Settings::load(&path), s, "saved once, loads the same");
    }

    #[test]
    fn apply_validates() {
        let mut s = Settings::default();
        let update = |json: &str| serde_json::from_str::<SettingsUpdate>(json).unwrap();
        assert!(s.apply(update(r#"{"language":"fr"}"#)).is_err());
        assert!(s.apply(update(r#"{"data_dir":"relative"}"#)).is_err());
        assert!(s.apply(update(r#"{"accent":"neon"}"#)).is_err());
        assert!(s.apply(update(r#"{"editor":"/usr/bin/evil"}"#)).is_err());
        assert_eq!(s, Settings::default(), "rejected updates change nothing");
        s.apply(update(r#"{"accent":"teal","launch_at_login":true}"#)).unwrap();
        assert_eq!((s.accent.as_str(), s.launch_at_login), ("teal", true));
        s.apply(update(r#"{"editor":"zed"}"#)).unwrap();
        assert_eq!(s.editor, "zed");
        s.apply(update(r#"{"terminal_keys":{"copy":"Ctrl+Alt+KeyC","clear":""}}"#)).unwrap();
        assert_eq!(s.terminal_keys.len(), 2);
        for bad in [r#"{"rm":"Ctrl+KeyR"}"#, r#"{"copy":"KeyC"}"#, r#"{"copy":"Shift+KeyC"}"#, r#"{"copy":"Shift+Ctrl+KeyC"}"#, r#"{"copy":"Ctrl+Key C"}"#, r#"{"copy":"Ctrl+"}"#, r#"{"copy":"Hyper+KeyC"}"#] {
            assert!(s.apply(update(&format!(r#"{{"terminal_keys":{bad}}}"#))).is_err(), "{bad}");
        }
        assert_eq!(s.terminal_keys.len(), 2, "rejected updates change nothing");
    }
}
