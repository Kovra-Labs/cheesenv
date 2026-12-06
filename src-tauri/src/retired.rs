//! Modules taken out of the registry (Docker CLI, Docker Compose). The Module
//! Hub only lists registry modules, so copies installed by an older version
//! are removed at start: their commands, files and settings, and the plugin
//! folders that version added to Docker's `config.json`.

use std::path::{Path, PathBuf};

use crate::modules;
use crate::paths::{service_id, write_atomic};
use crate::settings::ServiceSettings;
use crate::state::AppState;

const RETIRED: &[&str] = &["docker", "docker-compose"];
const PLUGIN_DIRS_KEY: &str = "cliPluginsExtraDirs";

pub fn cleanup(state: &AppState) {
    let layout = state.layout();
    let installed: Vec<_> =
        modules::list_installed(&layout).into_iter().filter(|m| RETIRED.contains(&m.name.as_str())).collect();
    if installed.is_empty() {
        return;
    }
    for m in &installed {
        let result = crate::runtimes::deactivate(&layout, m)
            .and_then(|()| modules::uninstall(&layout, &m.name, &m.version, true))
            .and_then(|()| {
                state.update_settings(|s| {
                    s.runtimes.remove(&m.name);
                    s.set_service(&service_id(&m.name, &m.version), ServiceSettings::default())
                })
            });
        if let Err(e) = result {
            eprintln!("[cheesenv] remove retired {}@{}: {e}", m.name, m.version);
        }
    }
    if let Some(file) = docker_config_file() {
        if let Some(new) = std::fs::read(&file).ok().and_then(|b| without_own_plugin_dirs(&b, &layout.modules())) {
            if let Err(e) = write_atomic(&file, &new) {
                eprintln!("[cheesenv] docker config: {e}");
            }
        }
    }
}

/// `$DOCKER_CONFIG/config.json`, else `~/.docker/config.json`.
fn docker_config_file() -> Option<PathBuf> {
    let dir = match std::env::var_os("DOCKER_CONFIG").filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?).join(".docker"),
    };
    dir.is_absolute().then(|| dir.join("config.json"))
}

/// The config without plugin folders under `modules`, or `None` when there is
/// nothing to change or the file is not understood (then it is left alone).
fn without_own_plugin_dirs(bytes: &[u8], modules: &Path) -> Option<Vec<u8>> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let serde_json::Value::Object(mut config) = serde_json::from_slice(bytes).ok()? else { return None };
    let old = config.get(PLUGIN_DIRS_KEY)?.as_array()?;
    let kept: Vec<serde_json::Value> =
        old.iter().filter(|v| !v.as_str().is_some_and(|d| Path::new(d).starts_with(modules))).cloned().collect();
    if kept.len() == old.len() {
        return None;
    }
    if kept.is_empty() {
        config.remove(PLUGIN_DIRS_KEY);
    } else {
        config.insert(PLUGIN_DIRS_KEY.into(), kept.into());
    }
    // Docker writes its config indented with tabs.
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b"\t"));
    serde::Serialize::serialize(&config, &mut ser).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules() -> PathBuf {
        std::env::temp_dir().join("cheesenv-test").join("modules")
    }

    fn ours() -> String {
        modules().join("docker-compose").join("5.8.1").to_string_lossy().into_owned()
    }

    #[test]
    fn removes_only_own_plugin_dirs() {
        let current = serde_json::json!({ "credsStore": "desktop", PLUGIN_DIRS_KEY: ["/opt/plugins", ours()] });
        let out: serde_json::Value =
            serde_json::from_slice(&without_own_plugin_dirs(current.to_string().as_bytes(), &modules()).unwrap()).unwrap();
        assert_eq!(out["credsStore"], "desktop");
        assert_eq!(out[PLUGIN_DIRS_KEY], serde_json::json!(["/opt/plugins"]));
    }

    #[test]
    fn drops_key_when_empty() {
        let current = serde_json::json!({ PLUGIN_DIRS_KEY: [ours()] }).to_string();
        let out: serde_json::Value =
            serde_json::from_slice(&without_own_plugin_dirs(current.as_bytes(), &modules()).unwrap()).unwrap();
        assert!(out.get(PLUGIN_DIRS_KEY).is_none());
    }

    #[test]
    fn leaves_unrelated_or_odd_config_alone() {
        for odd in ["not json", "[1,2]", r#"{"cliPluginsExtraDirs":"x"}"#, r#"{"cliPluginsExtraDirs":["/opt/p"]}"#, "{}"] {
            assert!(without_own_plugin_dirs(odd.as_bytes(), &modules()).is_none(), "{odd}");
        }
    }
}
