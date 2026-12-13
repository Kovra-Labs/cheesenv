// Commands listed here get generated `allow-<command>` permissions; the
// capability file decides which the webview may call (strict IPC per PRD §8).
const COMMANDS: &[&str] = &[
    "get_app_info",
    "get_settings",
    "update_settings",
    "registry_index",
    "registry_module",
    "install_module",
    "uninstall_module",
    "set_runtime",
    "list_services",
    "start_service",
    "stop_service",
    "restart_service",
    "start_all",
    "stop_all",
    "set_service_options",
    "check_port",
    "list_logs",
    "read_log",
    "clear_log",
    "open_service_url",
    "open_panel",
    "open_folder",
    "get_credentials",
    "sync_projects",
    "create_project",
    "sync_hosts",
    "set_project",
    "enable_https",
    "enable_low_ports",
    "open_project",
    "list_editors",
    "open_in_editor",
    "terminal_open",
    "terminal_write",
    "terminal_resize",
    "terminal_close",
    "global_path_status",
    "add_to_path",
    "remove_from_path",
    "path_report",
    "use_system_tools",
    "open_env_editor",
    "install_vc_redist",
    "panels_status",
    "enable_long_paths",
    "check_update",
    "install_update",
];

fn main() {
    // Registry baked into the app (see registry::REGISTRY_URL); a typo should
    // fail the build, not every install. HTTP is only for a local registry.
    println!("cargo:rerun-if-env-changed=CHEESENV_REGISTRY_URL");
    if let Ok(url) = std::env::var("CHEESENV_REGISTRY_URL") {
        let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
            .iter()
            .any(|p| url.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with([':', '/'])));
        let https = url.strip_prefix("https://").is_some_and(|r| !r.is_empty());
        assert!(
            (https || local) && !url.chars().any(|c| c.is_whitespace() || c.is_control()),
            "CHEESENV_REGISTRY_URL must be an https:// URL (http only for localhost), got {url:?}"
        );
    }
    build_windows_shim();
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}

/// Windows: compiles the command launcher (`shim/main.rs`, standard library
/// only) that `runtimes` copies into `<data>/bin`. Plain `rustc` for the
/// same target, with a static CRT so it runs without the VC++ runtime.
fn build_windows_shim() {
    println!("cargo:rerun-if-changed=shim/main.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("shim.exe");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let status = std::process::Command::new(rustc)
        .args(["--edition", "2021", "--crate-type", "bin", "--crate-name", "cheesenv_shim"])
        .args(["--target", &std::env::var("TARGET").unwrap()])
        .args(["-C", "opt-level=s", "-C", "panic=abort", "-C", "strip=symbols", "-C", "codegen-units=1"])
        .args(["-C", "target-feature=+crt-static"])
        .arg("-o")
        .arg(&out)
        .arg("shim/main.rs")
        .status()
        .expect("run rustc for shim/main.rs");
    assert!(status.success(), "building the Windows command launcher failed");
}
