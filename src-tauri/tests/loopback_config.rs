//! Configuration and pure-helper tests for the Linux production loopback HTTP
//! origin strategy (YouTube embed error 153 fix).
//!
//! These tests only read local files and exercise pure helpers; no server is
//! started and no network is used.

use std::fs;
use std::path::PathBuf;

use fetchly_lib::loopback;
use serde_json::Value;

fn repo_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri must be inside the repository root")
        .join(relative)
}

fn read_json(relative: &str) -> Value {
    let path = repo_path(relative);
    let raw = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|error| panic!("invalid JSON in {}: {error}", path.display()))
}

fn url(text: &str) -> url::Url {
    url::Url::parse(text).unwrap_or_else(|error| panic!("invalid test URL {text}: {error}"))
}

#[test]
fn loopback_origin_is_strict_loopback_http_with_explicit_port() {
    assert_eq!(loopback::LOOPBACK_HOST, "127.0.0.1");

    let origin = loopback::origin_for_port(43123).expect("valid loopback origin");
    assert_eq!(origin.scheme(), "http");
    assert_eq!(origin.host_str(), Some("127.0.0.1"));
    assert_eq!(origin.port(), Some(43123));
    assert_eq!(origin.path(), "/");
    assert_eq!(origin.as_str(), "http://127.0.0.1:43123/");
    assert_eq!(
        loopback::origin_label(43123),
        "http://127.0.0.1:43123".to_string()
    );
    assert!(!loopback::origin_label(43123).starts_with("https://"));
    assert!(!loopback::origin_label(43123).contains("localhost"));
    assert!(!loopback::origin_label(43123).contains("0.0.0.0"));

    assert!(matches!(
        loopback::origin_for_port(0),
        Err(loopback::LoopbackError::InvalidPort)
    ));
}

#[test]
fn ephemeral_plan_uses_a_nonzero_loopback_port_and_matching_origin() {
    let plan = loopback::plan_loopback().expect("loopback plan");
    assert_ne!(plan.port, 0);
    assert_eq!(plan.origin.port(), Some(plan.port));
    assert_eq!(plan.origin.host_str(), Some("127.0.0.1"));
    assert_eq!(
        plan.capability_origin(),
        format!("http://127.0.0.1:{}", plan.port)
    );

    let another = loopback::pick_loopback_port().expect("ephemeral port");
    assert_ne!(another, 0);
}

#[test]
fn runtime_config_declares_the_real_loopback_origin_as_app_url() {
    let origin = loopback::origin_for_port(43123).expect("valid loopback origin");
    let mut config = tauri::utils::config::Config::default();
    loopback::declare_loopback_app_url(&mut config, &origin);
    assert_eq!(
        config.build.frontend_dist,
        Some(tauri::utils::config::FrontendDist::Url(origin))
    );
}

#[test]
fn tauri_config_disables_autocreate_and_preserves_main_window_defaults() {
    let config = read_json("src-tauri/tauri.conf.json");
    let windows = config["app"]["windows"]
        .as_array()
        .expect("app.windows array");
    assert_eq!(windows.len(), 1, "only the main window may be configured");
    let window = windows[0].as_object().expect("window object");

    assert_eq!(
        window.get("create"),
        Some(&Value::Bool(false)),
        "window must be created in setup after logging and core state"
    );
    assert_eq!(window.get("title"), Some(&Value::String("Fetchly".into())));
    assert_eq!(window.get("width"), Some(&Value::Number(800.into())));
    assert_eq!(window.get("height"), Some(&Value::Number(600.into())));
    assert!(
        window.get("label").is_none() || window.get("label") == Some(&Value::String("main".into())),
        "window label must stay main (the default) so existing capabilities apply"
    );
    assert!(
        window.get("url").is_none(),
        "window URL is chosen at runtime (loopback HTTP or App index.html)"
    );

    let mut keys = window.keys().map(String::as_str).collect::<Vec<_>>();
    keys.sort_unstable();
    assert_eq!(keys, vec!["create", "height", "title", "width"]);

    // Build targets/base URLs remain unchanged: the loopback origin is chosen
    // at runtime and declared through Context::config_mut.
    assert_eq!(
        config["build"]["frontendDist"],
        Value::String("../dist".into())
    );
    assert_eq!(
        config["build"]["devUrl"],
        Value::String("http://localhost:1420".into())
    );
}

fn normalize_permissions(value: &Value) -> Vec<Value> {
    value
        .as_array()
        .expect("permissions must be an array")
        .iter()
        .map(|permission| {
            let Some(object) = permission.as_object() else {
                return permission.clone();
            };
            let mut normalized = object.clone();
            if normalized
                .get("deny")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
            {
                normalized.remove("deny");
            }
            Value::Object(normalized)
        })
        .collect()
}

#[test]
fn runtime_loopback_capability_mirrors_default_capability_permissions() {
    let default_capability = read_json("src-tauri/capabilities/default.json");
    let origin = "http://127.0.0.1:43123";
    let builder = loopback::loopback_capability(origin);
    let built = tauri::ipc::RuntimeCapability::build(builder);
    let tauri::utils::acl::capability::CapabilityFile::Capability(capability) = built else {
        panic!("CapabilityBuilder must produce a single capability");
    };
    let serialized = serde_json::to_value(&capability).expect("capability serializes");

    assert_eq!(
        serialized["identifier"],
        Value::String(loopback::LOOPBACK_CAPABILITY_ID.into())
    );
    assert_eq!(
        serialized["windows"],
        serde_json::json!([loopback::MAIN_WINDOW_LABEL])
    );
    assert_eq!(serialized["local"], Value::Bool(false));
    assert_eq!(
        serialized["remote"],
        serde_json::json!({ "urls": [origin] }),
        "remote capability must allow only the exact loopback origin"
    );
    assert!(
        serialized.get("platforms").is_none(),
        "capability activation is controlled by Linux-only plugin/window wiring"
    );

    assert_eq!(
        normalize_permissions(&serialized["permissions"]),
        normalize_permissions(&default_capability["permissions"]),
        "runtime capability must mirror every default.json permission in order"
    );
    assert_eq!(
        default_capability["windows"],
        serde_json::json!([loopback::MAIN_WINDOW_LABEL])
    );
    assert!(
        default_capability.get("local").is_none()
            || default_capability["local"] == Value::Bool(true),
        "default capability is local by default"
    );

    let permissions = serialized["permissions"].as_array().unwrap();
    let opener = permissions
        .iter()
        .find(|permission| {
            permission.get("identifier").and_then(Value::as_str) == Some("opener:allow-open-url")
        })
        .expect("scoped opener permission");
    assert_eq!(
        opener["allow"],
        serde_json::json!([{ "url": loopback::YOUTUBE_OPENER_SCOPE_URL }])
    );
    assert_eq!(opener["deny"], serde_json::json!([]));

    // No broadened permission categories may sneak into the loopback
    // capability (it mirrors default.json exactly).
    let identifiers = permissions
        .iter()
        .map(|permission| {
            permission
                .as_str()
                .or_else(|| permission.get("identifier").and_then(Value::as_str))
                .expect("permission identifier")
        })
        .collect::<Vec<_>>();
    for forbidden in [
        "fs:",
        "shell:",
        "http:",
        "process:",
        "clipboard-manager:",
        "global-shortcut:",
        "updater:",
        "dialog:default",
        "notification:default",
        "opener:default",
        "opener:allow-open-path",
    ] {
        assert!(
            !identifiers
                .iter()
                .any(|identifier| identifier.starts_with(forbidden)),
            "loopback capability must not include {forbidden}"
        );
    }
}

#[test]
fn remote_url_pattern_matches_only_the_exact_loopback_origin() {
    let pattern: tauri::utils::url::UrlPattern = "http://127.0.0.1:43123"
        .parse()
        .expect("valid loopback URL pattern");

    assert!(pattern.test(&url("http://127.0.0.1:43123")));
    assert!(pattern.test(&url("http://127.0.0.1:43123/")));
    assert!(pattern.test(&url("http://127.0.0.1:43123/index.html")));
    assert!(pattern.test(&url("http://127.0.0.1:43123/#/watch/jNQXAC9IVRw")));

    for rejected in [
        "http://127.0.0.1:43124/",
        "http://127.0.0.1:9999/",
        "http://127.0.0.1:4312/",
        "http://localhost:43123/",
        "https://127.0.0.1:43123/",
        "http://127.0.0.1.evil.example:43123/",
        "http://evil.example:43123/",
        "http://127.0.0.1:43123@evil.example/",
        "http://[::1]:43123/",
    ] {
        assert!(
            !pattern.test(&url(rejected)),
            "loopback remote scope must reject {rejected}"
        );
    }
}
