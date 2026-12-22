//! Configuration tests for T-003/T-206/T-601/T-604: CSP must allow the official
//! YouTube embed frame and `i.ytimg.com` thumbnails without opening the app to
//! arbitrary scripts/frames, and Tauri capabilities must stay least privilege
//! (the opener is scoped to validated YouTube watch URLs only, Settings only
//! receives the minimal `dialog:allow-open` picker permission, and
//! notifications receive only the exact notify/permission/listener commands
//! used by the T-604 host). These tests only read local files.

use std::{collections::BTreeMap, fs, path::PathBuf};

use serde_json::Value;

fn read_json(relative: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative);
    let raw = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|error| panic!("invalid JSON in {}: {error}", path.display()))
}

fn directives(csp: &str) -> BTreeMap<String, Vec<String>> {
    csp.split(';')
        .filter_map(|part| {
            let mut tokens = part.split_whitespace();
            let name = tokens.next()?.to_ascii_lowercase();
            let sources = tokens.map(str::to_string).collect::<Vec<_>>();
            Some((name, sources))
        })
        .collect()
}

fn csp_string(config: &Value, key: &str) -> String {
    config["app"]["security"][key]
        .as_str()
        .unwrap_or_else(|| panic!("app.security.{key} must be configured as a CSP string"))
        .to_string()
}

fn assert_youtube_only_frames(directives: &BTreeMap<String, Vec<String>>) {
    assert_eq!(
        directives.get("frame-src"),
        Some(&vec!["https://www.youtube.com".to_string()]),
        "frame-src must allow only the official YouTube embed origin"
    );
}

fn assert_thumbnail_images(directives: &BTreeMap<String, Vec<String>>) {
    assert_eq!(
        directives.get("img-src"),
        Some(&vec![
            "'self'".to_string(),
            "data:".to_string(),
            "https://i.ytimg.com".to_string()
        ]),
        "img-src must allow only self/data and i.ytimg.com thumbnails"
    );
}

fn assert_local_media_sources(directives: &BTreeMap<String, Vec<String>>) {
    assert_eq!(
        directives.get("media-src"),
        Some(&vec![
            "'self'".to_string(),
            "fetchly-media:".to_string(),
            "http://fetchly-media.localhost".to_string(),
            "http://127.0.0.1:*".to_string()
        ]),
        "media-src must allow only self, the local fetchly-media protocol origins, and the loopback media server"
    );
}

fn assert_no_broad_sources(directives: &BTreeMap<String, Vec<String>>) {
    for (name, sources) in directives {
        for source in sources {
            assert_ne!(source, "*", "CSP directive {name} must not use wildcard *");
            assert_ne!(
                source, "https:",
                "CSP directive {name} must not allow any HTTPS origin"
            );
            assert_ne!(
                source, "http:",
                "CSP directive {name} must not allow any HTTP origin"
            );
            if name != "img-src" {
                assert_ne!(
                    source, "data:",
                    "CSP directive {name} must not allow data: sources"
                );
            }
            assert_ne!(source, "blob:", "CSP directive {name} must not allow blob:");
        }
    }
}

#[test]
fn production_csp_is_strict_and_allows_the_official_embed() {
    let config = read_json("tauri.conf.json");
    let csp = csp_string(&config, "csp");
    let parsed = directives(&csp);

    assert_youtube_only_frames(&parsed);
    assert_thumbnail_images(&parsed);
    assert_local_media_sources(&parsed);
    assert_no_broad_sources(&parsed);

    assert_eq!(parsed.get("default-src"), Some(&vec!["'self'".to_string()]));
    assert_eq!(parsed.get("object-src"), Some(&vec!["'none'".to_string()]));
    assert_eq!(parsed.get("base-uri"), Some(&vec!["'self'".to_string()]));
    assert_eq!(parsed.get("form-action"), Some(&vec!["'self'".to_string()]));

    let script_src = parsed.get("script-src").expect("script-src present");
    assert!(script_src.iter().any(|source| source == "'self'"));
    assert!(
        script_src
            .iter()
            .any(|source| source == "'wasm-unsafe-eval'"),
        "WASM requires 'wasm-unsafe-eval'"
    );
    assert!(!script_src.iter().any(|source| source == "'unsafe-eval'"));
    assert!(!script_src.iter().any(|source| source == "'unsafe-inline'"));
    assert!(
        !script_src.iter().any(|source| source.contains("youtube")),
        "the iframe_api script must not be allow-listed in the production CSP"
    );

    let style_src = parsed.get("style-src").expect("style-src present");
    assert_eq!(style_src, &vec!["'self'".to_string()]);

    let connect_src = parsed.get("connect-src").expect("connect-src present");
    for required in ["'self'", "ipc:", "http://ipc.localhost"] {
        assert!(
            connect_src.iter().any(|source| source == required),
            "connect-src must include {required} for Tauri IPC and local assets"
        );
    }
}

#[test]
fn dev_csp_keeps_youtube_frames_and_allows_trunk_localhost() {
    let config = read_json("tauri.conf.json");
    let csp = csp_string(&config, "devCsp");
    let parsed = directives(&csp);

    assert_youtube_only_frames(&parsed);
    assert_thumbnail_images(&parsed);
    assert_local_media_sources(&parsed);
    assert_no_broad_sources(&parsed);

    let script_src = parsed.get("script-src").expect("script-src present");
    assert!(script_src.iter().any(|source| source == "'self'"));
    assert!(
        script_src
            .iter()
            .any(|source| source == "'wasm-unsafe-eval'"),
        "WASM requires 'wasm-unsafe-eval' in dev too"
    );
    assert!(!script_src.iter().any(|source| source == "'unsafe-eval'"));
    assert!(script_src.iter().any(|source| source == "'unsafe-inline'"));

    let connect_src = parsed.get("connect-src").expect("connect-src present");
    for required in [
        "'self'",
        "ipc:",
        "http://ipc.localhost",
        "ws://localhost:1420",
    ] {
        assert!(
            connect_src.iter().any(|source| source == required),
            "dev connect-src must include {required}"
        );
    }
    assert_eq!(
        parsed.get("frame-src"),
        Some(&vec!["https://www.youtube.com".to_string()])
    );
}

#[test]
fn capabilities_stay_least_privilege() {
    let capability = read_json("capabilities/default.json");

    let windows = capability["windows"]
        .as_array()
        .expect("capability windows array");
    assert_eq!(windows, &vec![Value::String("main".to_string())]);

    let permissions = capability["permissions"]
        .as_array()
        .expect("capability permissions array");

    let mut plain_permissions = Vec::new();
    let mut scoped_permissions = Vec::new();
    for permission in permissions {
        if let Some(name) = permission.as_str() {
            plain_permissions.push(name.to_string());
        } else {
            scoped_permissions.push(permission);
        }
    }
    assert_eq!(
        plain_permissions,
        vec![
            "core:default",
            "dialog:allow-open",
            "notification:allow-notify",
            "notification:allow-is-permission-granted",
            "notification:allow-request-permission",
            "notification:allow-register-listener",
            "notification:allow-remove-listener",
        ],
        "plain permissions must stay core defaults plus the minimal dialog picker and notification permissions"
    );
    assert_eq!(
        scoped_permissions.len(),
        1,
        "only the scoped YouTube opener permission may be extended"
    );

    let opener = scoped_permissions[0];
    assert_eq!(opener["identifier"], "opener:allow-open-url");
    assert!(
        opener.get("deny").is_none(),
        "the opener scope must not define deny entries"
    );
    let allow = opener["allow"]
        .as_array()
        .expect("opener allow scope array");
    assert_eq!(
        allow,
        &vec![serde_json::json!({
            "url": "https://www.youtube.com/watch[?]v=*"
        })],
        "opener scope must allow only canonical YouTube watch URLs"
    );
    for entry in allow {
        let object = entry.as_object().expect("scope entry object");
        assert_eq!(object.len(), 1, "scope entry must only contain url");
        let url = object["url"].as_str().expect("url pattern string");
        assert!(url.starts_with("https://www.youtube.com/watch[?]v="));
        assert!(!url.contains("http://"));
        assert!(!url.contains("youtu.be"));
        assert!(!url.contains("evil"));
    }

    let mut all_names = plain_permissions;
    all_names.extend(
        scoped_permissions
            .iter()
            .map(|permission| permission["identifier"].as_str().unwrap().to_string()),
    );
    let dialog_permissions: Vec<&str> = all_names
        .iter()
        .filter_map(|name| name.strip_prefix("dialog:"))
        .collect();
    assert_eq!(
        dialog_permissions,
        vec!["allow-open"],
        "dialogs are limited to the open picker only (no save/message/default permissions)"
    );
    let notification_permissions: Vec<&str> = all_names
        .iter()
        .filter_map(|name| name.strip_prefix("notification:"))
        .collect();
    assert_eq!(
        notification_permissions,
        vec![
            "allow-notify",
            "allow-is-permission-granted",
            "allow-request-permission",
            "allow-register-listener",
            "allow-remove-listener",
        ],
        "notifications are limited to displaying, permission check/request, and tap listener registration"
    );
    for forbidden in [
        "fs:",
        "shell:",
        "http:",
        "process:",
        "clipboard-manager:",
        "global-shortcut:",
        "opener:default",
        "opener:allow-default-urls",
        "opener:allow-open-path",
        "opener:allow-reveal-item-in-dir",
        "dialog:default",
        "dialog:allow-save",
        "dialog:allow-message",
        "dialog:allow-ask",
        "dialog:allow-confirm",
        "dialog:allow-open-url",
        "notification:default",
        "notification:allow-register-action-types",
        "notification:allow-batch",
        "notification:allow-cancel",
        "notification:allow-get-active",
        "notification:allow-get-pending",
        "notification:allow-check-permissions",
        "notification:allow-show",
        "notification:allow-list-channels",
        "notification:allow-create-channel",
        "notification:allow-delete-channel",
        "notification:allow-remove-active",
        "notification:allow-permission-state",
    ] {
        assert!(
            !all_names.iter().any(|name| name.starts_with(forbidden)),
            "unexpected elevated permission {forbidden}"
        );
    }
}

#[test]
fn opener_url_scope_matches_only_canonical_youtube_watch_urls() {
    // The opener plugin matches scope entries with `glob::Pattern`; `[?]`
    // matches the literal `?` query separator rather than a wildcard.
    let pattern =
        glob::Pattern::new("https://www.youtube.com/watch[?]v=*").expect("valid glob pattern");
    assert!(pattern.matches("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
    for rejected in [
        "https://www.youtube.com.evil.com/watch?v=dQw4w9WgXcQ",
        "https://evil.com/watch?v=dQw4w9WgXcQ",
        "http://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtu.be/dQw4w9WgXcQ",
        "https://www.youtube.com/watchXv=dQw4w9WgXcQ",
        "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
        "https://www.youtube.com/embed/dQw4w9WgXcQ",
        "javascript:alert(1)",
    ] {
        assert!(
            !pattern.matches(rejected),
            "opener scope must reject {rejected}"
        );
    }
}
