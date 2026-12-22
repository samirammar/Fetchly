//! Linux production loopback HTTP origin strategy for the embedded frontend.
//!
//! # Why this exists
//!
//! In production, Tauri normally serves the embedded Trunk `dist` frontend
//! from the custom `tauri://localhost` origin on Linux. YouTube's official
//! embedded player rejects that custom scheme as an `origin` (YouTube error
//! 153), and the player bridge deliberately never spoofs an origin. In
//! development the frontend is served from Trunk at `http://localhost:1420`,
//! which is a real HTTP origin and works; Windows production uses
//! `http://tauri.localhost`, which is also HTTP and remains unchanged.
//!
//! Linux production packages therefore serve the same embedded, read-only
//! frontend assets over a real local HTTP server using the official
//! [`tauri-plugin-localhost`] plugin. The main webview is pointed at
//! `http://127.0.0.1:<port>/`, so `window.location.origin` is a genuine
//! loopback HTTP origin and the existing player bridge forwards that exact
//! origin (percent-encoded) to the official YouTube embed. No origin is
//! spoofed, bypassed, or hard-coded.
//!
//! # Scope
//!
//! This path is registered only for `cfg!(target_os = "linux") &&
//! !tauri::is_dev()`:
//! - `tauri dev` (and non-Linux targets) keep `WebviewUrl::App("index.html")`
//!   (`http://localhost:1420` in dev, `http://tauri.localhost` on Windows).
//! - Only the Linux production build starts the loopback server.
//!
//! # Binding and port selection
//!
//! [`plan_loopback`] binds a standard `TcpListener` strictly to
//! `127.0.0.1:0` to let the OS pick an ephemeral free port, records that port,
//! and drops the probe listener so the localhost plugin can bind the same
//! loopback address with `host("127.0.0.1")`. If no port can be allocated the
//! caller logs a safe warning and falls back to the existing embedded
//! `WebviewUrl::App("index.html")` behavior (the app still launches).
//!
//! # Security caveat
//!
//! `tauri-plugin-localhost` is an unauthenticated loopback HTTP server and its
//! own documentation warns about that. Here the attack surface is deliberately
//! minimal:
//! - The server binds only to `127.0.0.1` (not `0.0.0.0` or a LAN interface).
//! - It only serves the embedded public frontend assets through Tauri's
//!   `AssetResolver` (the app's own HTML/JS/CSS/WASM); it exposes no
//!   filesystem access, no download/library data, no custom routes, and no
//!   secrets, credentials, or tokens.
//! - Any local process can connect to the loopback server and fetch those
//!   public frontend assets. That is the same static bundle shipped inside the
//!   application binary; it grants no IPC or data access by itself.
//! - Tauri IPC remains protected by Tauri's ACL and invoke key. The runtime
//!   remote capability built by [`loopback_capability`] is scoped to window
//!   `main`, disables the local context (`.local(false)`), allows only the
//!   exact loopback URL (`http://127.0.0.1:<port>`), and mirrors the existing
//!   least-privilege permissions from `capabilities/default.json`:
//!   `core:default`, the open-only dialog permission, the five notification
//!   permissions, and the YouTube-watch-only `opener:allow-open-url` scope. No
//!   broad filesystem/shell/HTTP permissions are added.
//!
//! Tauri treats an HTTP page as a remote origin for ACL purposes. Remote
//! requests to Fetchly's own custom commands would require an app ACL manifest
//! (not configured in this app), so [`declare_loopback_app_url`] also sets the
//! runtime `build.frontendDist` to the actual loopback URL. That is the same
//! mechanism Tauri uses for an HTTP `frontendDist` URL: Tauri recognizes
//! exactly that loopback origin as the app URL, keeps the existing `default`
//! local capability (window `main`, least privilege) and custom-command IPC
//! working, and does not grant anything to other origins. The exact-origin
//! remote capability is also registered as requested/explicit authorization
//! for the loopback origin.

use tauri::ipc::CapabilityBuilder;
use tauri::utils::config::{Config, FrontendDist};
use url::Url;

/// Loopback IPv4 address the HTTP server binds to and the frontend is served
/// from. Never use `0.0.0.0` or a LAN-reachable address here.
pub const LOOPBACK_HOST: &str = "127.0.0.1";

/// Main window label; must match `capabilities/default.json` (`windows:
/// ["main"]`) and the runtime loopback capability.
pub const MAIN_WINDOW_LABEL: &str = "main";

/// Main window title (preserved from `tauri.conf.json`).
pub const MAIN_WINDOW_TITLE: &str = "Fetchly";

/// Main window inner width in logical pixels (preserved from
/// `tauri.conf.json`).
pub const MAIN_WINDOW_WIDTH: f64 = 800.0;

/// Main window inner height in logical pixels (preserved from
/// `tauri.conf.json`).
pub const MAIN_WINDOW_HEIGHT: f64 = 600.0;

/// Identifier of the runtime remote capability for the Linux loopback origin.
pub const LOOPBACK_CAPABILITY_ID: &str = "linux-loopback-origin";

/// The single allowed opener scope, mirrored from `capabilities/default.json`:
/// canonical public YouTube watch URLs only.
pub const YOUTUBE_OPENER_SCOPE_URL: &str = "https://www.youtube.com/watch[?]v=*";

/// Safe error categories for loopback setup. No paths, raw OS errors, or
/// secrets are included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LoopbackError {
    /// No ephemeral port could be bound on `127.0.0.1`.
    #[error("unable to bind an ephemeral loopback port")]
    PortUnavailable,
    /// Port `0` cannot be used as an explicit origin port.
    #[error("invalid loopback port")]
    InvalidPort,
    /// The loopback HTTP origin URL could not be constructed.
    #[error("invalid loopback origin URL")]
    InvalidOrigin,
}

/// Resolved Linux production loopback configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopbackPlan {
    /// Ephemeral loopback port selected for this process.
    pub port: u16,
    /// Parsed HTTP origin URL (`http://127.0.0.1:<port>/`).
    pub origin: Url,
}

impl LoopbackPlan {
    /// Exact loopback origin text without a trailing slash, used as the
    /// runtime capability `remote` URL pattern.
    pub fn capability_origin(&self) -> String {
        origin_label(self.port)
    }
}

/// Canonical `http://127.0.0.1:<port>` text for an explicitly selected port.
/// Port `0` is not a valid origin port for a webview URL.
pub fn origin_label(port: u16) -> String {
    format!("http://{LOOPBACK_HOST}:{port}")
}

/// Builds the strict loopback HTTP origin URL for `port`.
///
/// Only `http://127.0.0.1:<port>` (a non-zero port) is produced; the host is
/// never `localhost`, `0.0.0.0`, or an external address.
pub fn origin_for_port(port: u16) -> Result<Url, LoopbackError> {
    if port == 0 {
        return Err(LoopbackError::InvalidPort);
    }
    Url::parse(&origin_label(port)).map_err(|_| LoopbackError::InvalidOrigin)
}

/// Asks the OS for an ephemeral free port bound strictly to `127.0.0.1`.
///
/// The probe listener is dropped before returning so the localhost plugin can
/// bind the returned port. There is a small unavoidable TOCTOU window between
/// dropping the probe and the plugin binding; failure to allocate a port is
/// reported as [`LoopbackError::PortUnavailable`] so callers can fall back
/// safely.
pub fn pick_loopback_port() -> Result<u16, LoopbackError> {
    let listener = std::net::TcpListener::bind((LOOPBACK_HOST, 0))
        .map_err(|_| LoopbackError::PortUnavailable)?;
    let addr = listener
        .local_addr()
        .map_err(|_| LoopbackError::PortUnavailable)?;
    let port = addr.port();
    drop(listener);
    if port == 0 || !addr.ip().is_loopback() {
        return Err(LoopbackError::PortUnavailable);
    }
    Ok(port)
}

/// Picks an ephemeral loopback port and builds its strict HTTP origin.
pub fn plan_loopback() -> Result<LoopbackPlan, LoopbackError> {
    let port = pick_loopback_port()?;
    let origin = origin_for_port(port)?;
    Ok(LoopbackPlan { port, origin })
}

/// Declares the real loopback HTTP origin as the runtime app URL.
///
/// Tauri treats URLs relative to the configured app URL as local. Setting
/// `build.frontendDist` to `FrontendDist::Url(origin)` at runtime (via the
/// public `Context::config_mut` API) makes Tauri recognize exactly this
/// loopback origin as the app URL without editing the committed
/// `tauri.conf.json` (the build still embeds the Trunk `dist` assets exactly
/// as before). This keeps the existing local `default` capability and
/// custom-command IPC working for the loopback page; it does not broaden any
/// capability to other origins.
pub fn declare_loopback_app_url(config: &mut Config, origin: &Url) {
    config.build.frontend_dist = Some(FrontendDist::Url(origin.clone()));
}

/// Builds the runtime remote capability for the exact loopback origin.
///
/// Scoped to window `main`, `.local(false)`, and `.remote(origin_url)`, with
/// every permission from `capabilities/default.json` mirrored in the same
/// least-privilege order. The opener scope stays restricted to canonical
/// YouTube watch URLs.
pub fn loopback_capability(origin_url: &str) -> CapabilityBuilder {
    CapabilityBuilder::new(LOOPBACK_CAPABILITY_ID)
        .window(MAIN_WINDOW_LABEL)
        .local(false)
        .remote(origin_url.to_string())
        .permission("core:default")
        .permission("dialog:allow-open")
        .permission("notification:allow-notify")
        .permission("notification:allow-is-permission-granted")
        .permission("notification:allow-request-permission")
        .permission("notification:allow-register-listener")
        .permission("notification:allow-remove-listener")
        .permission_scoped(
            "opener:allow-open-url",
            vec![serde_json::json!({ "url": YOUTUBE_OPENER_SCOPE_URL })],
            Vec::<serde_json::Value>::new(),
        )
}
