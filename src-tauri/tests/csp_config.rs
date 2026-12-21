//! Configuration tests for T-003: CSP must allow the official YouTube embed
//! frame without opening the app to arbitrary scripts/frames, and Tauri
//! capabilities must stay least privilege. These tests only read local files.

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
    let names = permissions
        .iter()
        .map(|permission| {
            permission
                .as_str()
                .expect("permission entry must be a string")
                .to_string()
        })
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 2, "do not add extra permissions in T-003");
    assert!(names.iter().any(|name| name == "core:default"));
    assert!(names.iter().any(|name| name == "opener:default"));

    for forbidden in [
        "fs:",
        "shell:",
        "http:",
        "process:",
        "clipboard-manager:",
        "dialog:",
        "global-shortcut:",
    ] {
        assert!(
            !names.iter().any(|name| name.starts_with(forbidden)),
            "unexpected elevated permission {forbidden}"
        );
    }
}
