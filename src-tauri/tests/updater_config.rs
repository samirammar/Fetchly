//! Configuration and signing tests for T-801: updater config must use HTTPS
//! GitHub Releases with a real embedded minisign public key, signed-version
//! binding, active updater artifacts, least-privilege UI capabilities, and a
//! release workflow that only references signing secrets via GitHub secrets.
//!
//! These tests only read local files and verify a committed public signature
//! fixture with the same `minisign-verify` crate that `tauri-plugin-updater`
//! uses before installing an update. No private key material is present.

use std::fs;
use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use serde_json::Value;

/// Sample payload signed for version `1.0.0` by the dedicated updater signing
/// key whose public key is embedded in `tauri.conf.json`. Only the signature
/// and payload (both public) are checked in; the private key stays outside the
/// repository.
const SIGNED_SAMPLE: &[u8] = b"fetchly-updater-signature-test-v1";
const SIGNED_SAMPLE_VERSION: &str = "1.0.0";
const SAMPLE_SIGNATURE_BASE64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSZVNYdDFzT2dlMWdIS1pqM3dLUXdGSzhBWVBsUVg3c3NmUkU1bE5zY0VpYmpUMDZsdmJlUERWc1JuSG5RYzJBN1NSMzUrZTZWaEU3ejA0QkFOamFJbDdTdkFYVjYxS2c4PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3OTA1NzE1CWZpbGU6dDgwMS1zYW1wbGUuYmluCXZlcnNpb246MS4wLjAKUG0zWXY1M2NjSnp6c29BSmpzNnRVdjJBWjhRbXoxSnRQMXh2eE9RemdpRU9HZ3BqUGlkN3hCWG1lYWVmN2FqQk5RTEtZWHBLMTluZjFvUU9Pbmg2Q1E9PQo=";

fn repo_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri must be inside the repository root")
        .join(relative)
}

fn read_text(relative: &str) -> String {
    let path = repo_path(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

fn read_json(relative: &str) -> Value {
    let raw = read_text(relative);
    serde_json::from_str(&raw).unwrap_or_else(|error| panic!("invalid JSON in {relative}: {error}"))
}

fn decode_public_key_text(pubkey_base64: &str) -> String {
    let bytes = STANDARD
        .decode(pubkey_base64.trim())
        .expect("configured updater pubkey must be valid base64");
    String::from_utf8(bytes).expect("configured updater pubkey must decode to UTF-8")
}

/// Mirrors the verification steps in `tauri-plugin-updater` 2.14.1
/// (`verify_signature`): base64 decode pubkey/signature, parse with
/// `minisign_verify`, and verify the payload with the prehashed/global
/// signature requirements enabled. The plugin runs this before installing and
/// additionally enforces `requireSignedVersion` against the announced version.
fn verify_like_plugin(
    pubkey_base64: &str,
    data: &[u8],
    signature_base64: &str,
) -> Result<(), String> {
    let public_key_text = decode_public_key_text(pubkey_base64);
    let public_key = PublicKey::decode(&public_key_text).map_err(|error| error.to_string())?;
    let signature_bytes = STANDARD
        .decode(signature_base64.trim())
        .map_err(|error| error.to_string())?;
    let signature_text = String::from_utf8(signature_bytes).map_err(|error| error.to_string())?;
    let signature = Signature::decode(&signature_text).map_err(|error| error.to_string())?;
    public_key
        .verify(data, &signature, true)
        .map_err(|error| error.to_string())
}

fn configured_pubkey(config: &Value) -> String {
    config["plugins"]["updater"]["pubkey"]
        .as_str()
        .expect("plugins.updater.pubkey must be a string")
        .to_owned()
}

#[test]
fn updater_config_is_signed_https_and_requires_signed_versions() {
    let config = read_json("src-tauri/tauri.conf.json");
    let updater_value = config["plugins"]["updater"].clone();
    assert!(
        updater_value.is_object(),
        "plugins.updater must be configured in tauri.conf.json"
    );

    // Deserialize with the plugin's own Config type: this validates the
    // endpoint scheme (HTTPS), required pubkey, and accepted config keys.
    let plugin_config: tauri_plugin_updater::Config = serde_json::from_value(updater_value.clone())
        .expect("plugins.updater must match tauri-plugin-updater's Config schema");

    assert!(
        !plugin_config.pubkey.trim().is_empty(),
        "updater pubkey must not be empty"
    );
    let pubkey_upper = plugin_config.pubkey.to_uppercase();
    for placeholder in [
        "PLACEHOLDER",
        "REPLACE",
        "TODO",
        "CHANGEME",
        "YOUR_PUBLIC_KEY",
    ] {
        assert!(
            !pubkey_upper.contains(placeholder),
            "updater pubkey must not be a placeholder ({placeholder})"
        );
    }
    assert!(
        plugin_config.pubkey.len() > 80,
        "updater pubkey must be a real base64-encoded minisign public key"
    );
    let public_key_text = decode_public_key_text(&plugin_config.pubkey);
    assert!(
        public_key_text.starts_with("untrusted comment: minisign public key:"),
        "updater pubkey must be a minisign public key"
    );
    assert!(
        public_key_text.contains("\nRW"),
        "decoded updater pubkey must contain the base64 key line"
    );
    assert!(
        !public_key_text.contains("secret key"),
        "updater config must contain only the public key"
    );
    assert!(PublicKey::decode(&public_key_text).is_ok());

    let expected_endpoint =
        "https://github.com/samirammar/Fetchly/releases/latest/download/latest.json";
    assert_eq!(
        plugin_config
            .endpoints
            .iter()
            .map(|url| url.as_str().to_owned())
            .collect::<Vec<_>>(),
        vec![expected_endpoint.to_owned()],
        "updater must target only the signed GitHub Releases latest.json manifest"
    );
    let endpoint = &plugin_config.endpoints[0];
    assert_eq!(endpoint.scheme(), "https");
    assert_eq!(endpoint.host_str(), Some("github.com"));
    assert!(
        !expected_endpoint.contains("http://"),
        "updater endpoint must never use plaintext HTTP"
    );

    assert!(
        plugin_config.require_signed_version,
        "requireSignedVersion must bind signed artifacts to the announced version"
    );
    assert!(
        !plugin_config.allow_downgrades,
        "allowDowngrades must stay disabled"
    );
    assert!(
        !plugin_config.dangerous_insecure_transport_protocol,
        "dangerous insecure transport protocol must stay disabled"
    );
    assert!(
        !plugin_config.dangerous_accept_invalid_certs,
        "invalid TLS certificates must never be accepted"
    );
    assert!(
        !plugin_config.dangerous_accept_invalid_hostnames,
        "invalid TLS hostnames must never be accepted"
    );
    assert!(
        plugin_config.windows.is_none(),
        "no custom Windows updater options (such as quiet/silent install mode) may be configured"
    );
    assert!(
        !updater_value.to_string().contains("\"quiet\""),
        "updater must not configure silent Windows install mode"
    );

    assert_eq!(
        config["bundle"]["createUpdaterArtifacts"],
        Value::Bool(true),
        "bundle.createUpdaterArtifacts must be enabled for signed updater artifacts"
    );
    assert_eq!(config["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(config["identifier"], "com.samirammar.fetchly");
    assert_eq!(config["productName"], "Fetchly");
    // Existing T-703/T-704/T-706 packaging settings must remain intact.
    for resource in [
        "../docs/user-guide.md",
        "../docs/usage-policy.md",
        "../docs/engine-setup.md",
        "../docs/keyboard-shortcuts.md",
        "../THIRD_PARTY_LICENSES.md",
        "../LICENSE",
    ] {
        assert!(
            config["bundle"]["resources"].get(resource).is_some(),
            "bundle resource {resource} must be preserved"
        );
    }
    assert!(config["bundle"]["linux"]["deb"].is_object());
    assert!(config["bundle"]["windows"]["nsis"].is_object());
    assert!(config["bundle"]["windows"]["wix"].is_object());
}

#[test]
fn updater_config_and_workflow_contain_no_private_key_material() {
    let config_text = read_text("src-tauri/tauri.conf.json");
    for forbidden in [
        "minisign encrypted secret key",
        "secret key",
        "TAURI_SIGNING_PRIVATE_KEY",
        "updater.key",
        "updater.password",
        "privateKey",
        "private_key",
    ] {
        assert!(
            !config_text.contains(forbidden),
            "tauri.conf.json must not contain private/signing secret material ({forbidden})"
        );
    }

    let gitignore = read_text(".gitignore");
    for pattern in [
        "updater.key",
        "updater.key.pub",
        "updater.password",
        "*.key",
    ] {
        assert!(
            gitignore.lines().any(|line| line.trim() == pattern),
            ".gitignore must protect updater key/password files ({pattern})"
        );
    }

    let workflow = read_text(".github/workflows/release.yml");
    assert!(
        !workflow.contains("minisign encrypted secret key"),
        "release workflow must not embed a private key"
    );
    assert!(
        !workflow.contains("untrusted comment: minisign"),
        "release workflow must not embed key material"
    );
    assert!(
        !workflow.contains(&configured_pubkey(&read_json("src-tauri/tauri.conf.json"))[..40]),
        "release workflow must not embed key contents"
    );
    // Only secret references may carry signing material.
    assert!(
        workflow.contains("TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}")
    );
    assert!(workflow.contains(
        "TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD }}"
    ));
    for line in workflow.lines() {
        let trimmed = line.trim();
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if matches!(
            key,
            "TAURI_SIGNING_PRIVATE_KEY" | "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"
        ) && !value.contains("${{ secrets.")
        {
            panic!("signing key env must come only from GitHub secrets: {trimmed}");
        }
    }
}

#[test]
fn updater_uses_core_rust_api_without_broadening_ui_capabilities() {
    let capability = read_json("src-tauri/capabilities/default.json");
    let permissions = capability["permissions"]
        .as_array()
        .expect("capability permissions array");
    let mut names = Vec::new();
    for permission in permissions {
        if let Some(name) = permission.as_str() {
            names.push(name.to_string());
        } else if let Some(name) = permission.get("identifier").and_then(Value::as_str) {
            names.push(name.to_string());
        }
    }
    assert!(
        !names.iter().any(|name| name.starts_with("updater:")),
        "the UI must not receive JavaScript updater permissions; the core calls the plugin Rust API"
    );
    assert_eq!(
        names,
        vec![
            "core:default",
            "dialog:allow-open",
            "notification:allow-notify",
            "notification:allow-is-permission-granted",
            "notification:allow-request-permission",
            "notification:allow-register-listener",
            "notification:allow-remove-listener",
            "opener:allow-open-url",
        ],
        "capabilities must remain the existing least-privilege set"
    );
    // No UI-visible built-in updater dialog/plugin JS configuration is enabled.
    let config = read_json("src-tauri/tauri.conf.json");
    assert!(
        config["plugins"]["updater"].get("dialog").is_none(),
        "no built-in blocking updater dialog config may be enabled"
    );
    assert!(
        !read_text("src-tauri/src/lib.rs")
            .contains("tauri_plugin_updater::Builder::new().build().dialog"),
        "the Rust plugin builder has no built-in dialog"
    );
}

#[test]
fn release_workflow_builds_signed_platform_artifacts_and_latest_json() {
    let workflow = read_text(".github/workflows/release.yml");
    for required in [
        "tags:",
        "- \"v*\"",
        "workflow_dispatch:",
        "contents: read",
        "contents: write",
        "ubuntu-22.04",
        "windows-latest",
        "needs: linux",
        "tauri-apps/tauri-action@v0",
        "tauriScript: cargo tauri",
        "args: --bundles deb,appimage",
        "args: --bundles nsis,msi",
        "includeUpdaterJson: true",
        "updaterJsonPreferNsis: true",
        "GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}",
        "https://github.com/samirammar/Fetchly",
    ] {
        if required.starts_with("https://github.com/samirammar/Fetchly") {
            // The endpoint lives in tauri.conf.json; the workflow references
            // the same repository implicitly through GitHub Actions.
            assert!(read_text("src-tauri/tauri.conf.json").contains(required));
        } else {
            assert!(
                workflow.contains(required),
                "release workflow missing required configuration: {required}"
            );
        }
    }
    assert!(
        !workflow.to_lowercase().contains("pull_request"),
        "release workflow must not trigger on pull requests"
    );
}

#[test]
fn updater_public_key_accepts_valid_signature_and_rejects_tampering() {
    let config = read_json("src-tauri/tauri.conf.json");
    let pubkey = configured_pubkey(&config);
    assert!(
        verify_like_plugin(&pubkey, SIGNED_SAMPLE, SAMPLE_SIGNATURE_BASE64).is_ok(),
        "the configured updater public key must accept the committed valid signature"
    );

    let signature_text =
        String::from_utf8(STANDARD.decode(SAMPLE_SIGNATURE_BASE64.trim()).unwrap())
            .expect("signature text is UTF-8");
    assert!(signature_text.contains("trusted comment:"));
    assert!(
        signature_text.contains(&format!("version:{SIGNED_SAMPLE_VERSION}")),
        "signature must embed the signed app version for requireSignedVersion"
    );

    // Tampered payload bytes are rejected.
    let mut tampered_payload = SIGNED_SAMPLE.to_vec();
    let last = tampered_payload.last_mut().expect("payload non-empty");
    *last ^= 0x01;
    assert!(
        verify_like_plugin(&pubkey, &tampered_payload, SAMPLE_SIGNATURE_BASE64).is_err(),
        "tampered update payload must be rejected"
    );

    // Tampered trusted comment (announced version) is rejected by the global
    // signature check, and requireSignedVersion additionally binds the version.
    let tampered_comment = signature_text.replace("version:1.0.0", "version:9.9.9");
    assert_ne!(tampered_comment, signature_text);
    let tampered_comment_b64 = STANDARD.encode(tampered_comment.as_bytes());
    assert!(
        verify_like_plugin(&pubkey, SIGNED_SAMPLE, &tampered_comment_b64).is_err(),
        "tampered signed trusted comment/version must be rejected"
    );

    // Tampered global signature bytes are rejected (decode or verify failure).
    let mut signature_lines: Vec<String> = signature_text.lines().map(str::to_owned).collect();
    let last_line = signature_lines
        .last_mut()
        .expect("signature text must have a signature line");
    let replacement = if last_line.starts_with('A') { 'B' } else { 'A' };
    let mut chars: Vec<char> = last_line.chars().collect();
    chars[0] = replacement;
    *last_line = chars.into_iter().collect();
    let tampered_sig_text = signature_lines.join("\n");
    let tampered_sig_b64 = STANDARD.encode(tampered_sig_text.as_bytes());
    assert!(
        verify_like_plugin(&pubkey, SIGNED_SAMPLE, &tampered_sig_b64).is_err(),
        "tampered signature bytes must be rejected"
    );

    // Malformed signature/base64 and wrong public keys are rejected.
    assert!(verify_like_plugin(&pubkey, SIGNED_SAMPLE, "not-base64!!").is_err());
    assert!(
        verify_like_plugin(
            "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXkgRTc2MjBGMTg0MkI0RTgxRgpSV1FmNkxSQ0dBOWk1M21sWWVjTzRJelQ1MVRHUHB2V3VjTlNDaDFDQk0wUVRhTG43M1k3R0ZPMw==",
            SIGNED_SAMPLE,
            SAMPLE_SIGNATURE_BASE64
        )
        .is_err(),
        "a different public key must not verify the artifact"
    );
}
