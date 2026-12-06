//! Docker CLI plugins from modules (Docker Compose, …), so `docker compose`
//! works and not only `docker-compose`. Docker looks for `docker-<name>`
//! executables in `~/.docker/cli-plugins`, a few system folders and the
//! `cliPluginsExtraDirs` of its `config.json`; there is no environment
//! variable for it. CheesEnv lists the folder of each installed plugin module
//! there and takes it out again on uninstall. Other entries and settings in
//! the file are kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::AppResult;
use crate::modules::InstalledModule;
use crate::paths::{write_atomic, Layout};

const KEY: &str = "cliPluginsExtraDirs";

/// Whether shim `cmd → rel` is a Docker CLI plugin: `docker-<name>`, run
/// from a file of that name (`.exe` on Windows), as Docker requires.
fn is_plugin(cmd: &str, rel: &str) -> bool {
    let file = Path::new(rel).file_name().and_then(|f| f.to_str()).unwrap_or("");
    let file = file.strip_suffix(".exe").unwrap_or(file);
    cmd.strip_prefix("docker-").is_some_and(|n| !n.is_empty()) && file == cmd
}

/// Folders holding plugins: per module, its default version if installed,
/// else the newest one (`installed` is sorted newest first).
pub fn plugin_dirs(layout: &Layout, installed: &[InstalledModule], defaults: &BTreeMap<String, String>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let chosen = installed.iter().filter(|m| match defaults.get(&m.name) {
        Some(v) if installed.iter().any(|o| o.name == m.name && &o.version == v) => &m.version == v,
        _ => true,
    });
    for m in chosen {
        if !seen.insert(m.name.clone()) {
            continue;
        }
        let root = layout.module_dir(&m.name, &m.version);
        for (cmd, rel) in &m.shims {
            let Some(dir) = is_plugin(cmd, rel).then(|| root.join(rel)).and_then(|f| f.parent().map(PathBuf::from)) else {
                continue;
            };
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

/// `$DOCKER_CONFIG/config.json`, else `~/.docker/config.json`.
fn config_file() -> Option<PathBuf> {
    let dir = match std::env::var_os("DOCKER_CONFIG").filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => {
            let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
            PathBuf::from(home).join(".docker")
        }
    };
    dir.is_absolute().then(|| dir.join("config.json"))
}

/// Makes the plugin folders in Docker's config match the installed modules.
pub fn sync(layout: &Layout, installed: &[InstalledModule], defaults: &BTreeMap<String, String>) -> AppResult<()> {
    let Some(file) = config_file() else { return Ok(()) };
    let want: Vec<String> =
        plugin_dirs(layout, installed, defaults).iter().map(|d| d.to_string_lossy().into_owned()).collect();
    if let Some(new) = updated_config(std::fs::read(&file).ok().as_deref(), &want, &layout.modules())? {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_atomic(&file, &new)?;
    }
    Ok(())
}

/// The new content of `config.json`, or `None` when it needs no change or is
/// not something CheesEnv understands (then it is left alone). Entries under
/// `modules` are CheesEnv's own and are replaced by `want`.
fn updated_config(current: Option<&[u8]>, want: &[String], modules: &Path) -> AppResult<Option<Vec<u8>>> {
    let mut config = match current {
        None if want.is_empty() => return Ok(None),
        None => serde_json::Map::new(),
        Some(bytes) => {
            let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
            if bytes.iter().all(u8::is_ascii_whitespace) {
                serde_json::Map::new()
            } else {
                match serde_json::from_slice(bytes) {
                    Ok(serde_json::Value::Object(map)) => map,
                    _ => return Ok(None),
                }
            }
        }
    };
    let old: Vec<String> = match config.get(KEY) {
        None => Vec::new(),
        Some(serde_json::Value::Array(a)) if a.iter().all(|v| v.is_string()) => {
            a.iter().filter_map(|v| v.as_str().map(String::from)).collect()
        }
        Some(_) => return Ok(None),
    };
    let mut new: Vec<String> = old.iter().filter(|d| !Path::new(d.as_str()).starts_with(modules)).cloned().collect();
    new.extend(want.iter().cloned());
    if new == old {
        return Ok(None);
    }
    if new.is_empty() {
        config.remove(KEY);
    } else {
        config.insert(KEY.into(), new.into());
    }
    // Docker writes its config indented with tabs.
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b"\t"));
    serde::Serialize::serialize(&config, &mut ser)?;
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules() -> PathBuf {
        std::env::temp_dir().join("cheesenv-test").join("modules")
    }

    fn ours(v: &str) -> String {
        modules().join("docker-compose").join(v).to_string_lossy().into_owned()
    }

    fn parse(bytes: &[u8]) -> serde_json::Value {
        serde_json::from_slice(bytes).unwrap()
    }

    #[test]
    fn plugin_names() {
        assert!(is_plugin("docker-compose", "docker-compose"));
        assert!(is_plugin("docker-compose", "docker-compose.exe"));
        assert!(is_plugin("docker-buildx", "bin/docker-buildx"));
        assert!(!is_plugin("docker", "docker.exe"));
        assert!(!is_plugin("docker-", "docker-"));
        assert!(!is_plugin("docker-compose", "compose.exe"));
        assert!(!is_plugin("php", "php.exe"));
    }

    #[test]
    fn adds_to_missing_or_empty_config() {
        let want = vec![ours("5.8.1")];
        for current in [None, Some(&b""[..]), Some(&b"\xEF\xBB\xBF{}"[..])] {
            let out = updated_config(current, &want, &modules()).unwrap().unwrap();
            assert_eq!(parse(&out)[KEY], serde_json::json!(want));
        }
        assert!(updated_config(None, &[], &modules()).unwrap().is_none(), "no file is created for nothing");
    }

    #[test]
    fn keeps_other_settings_and_entries() {
        let current = serde_json::json!({
            "auths": { "ghcr.io": {} },
            "credsStore": "desktop",
            KEY: ["/opt/plugins", ours("5.7.0")],
        });
        let out = updated_config(Some(current.to_string().as_bytes()), &[ours("5.8.1")], &modules()).unwrap().unwrap();
        let out = parse(&out);
        assert_eq!(out["credsStore"], "desktop");
        assert_eq!(out["auths"], current["auths"]);
        assert_eq!(out[KEY], serde_json::json!(["/opt/plugins", ours("5.8.1")]));
    }

    #[test]
    fn removes_only_its_own_entries() {
        let current = serde_json::json!({ KEY: [ours("5.8.1")], "detachKeys": "ctrl-x" }).to_string();
        let out = parse(&updated_config(Some(current.as_bytes()), &[], &modules()).unwrap().unwrap());
        assert!(out.get(KEY).is_none());
        assert_eq!(out["detachKeys"], "ctrl-x");
    }

    #[test]
    fn leaves_unknown_or_unchanged_config_alone() {
        let want = [ours("5.8.1")];
        let same = serde_json::json!({ KEY: want }).to_string();
        assert!(updated_config(Some(same.as_bytes()), &want, &modules()).unwrap().is_none());
        for odd in ["not json", "[1,2]", r#"{"cliPluginsExtraDirs":"x"}"#] {
            assert!(updated_config(Some(odd.as_bytes()), &want, &modules()).unwrap().is_none(), "{odd}");
        }
    }
}
