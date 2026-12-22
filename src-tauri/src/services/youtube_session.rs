//! Local YouTube session cookie handoff for authorized `yt-dlp` runs (T-807).
//!
//! The app's own official WebView session cookies may be handed to a locally
//! spawned `yt-dlp` process only while the non-secret connected flag is set.
//! Cookies are serialized into a temporary Netscape cookie file created with
//! mode `0600` on Unix (in a unique user temp path) and removed by RAII when
//! the engine call finishes. Cookie values are never logged, stored in SQLite,
//! returned through IPC, or placed in command-line arguments; only the
//! temporary file path is passed via `--cookies <path>`.
//!
//! External browser cookie extraction and `--cookies-from-browser` are not
//! implemented here and remain forbidden.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use sqlx::SqlitePool;
use uuid::Uuid;

use crate::repositories::get_youtube_auth;

/// Maximum cookies accepted in one temporary jar.
pub const MAX_SESSION_COOKIES: usize = 256;
/// Maximum cookie name length in bytes.
pub const MAX_COOKIE_NAME_BYTES: usize = 256;
/// Maximum cookie value length in bytes.
pub const MAX_COOKIE_VALUE_BYTES: usize = 8192;
/// Maximum cookie domain length in bytes.
pub const MAX_COOKIE_DOMAIN_BYTES: usize = 255;
/// Maximum cookie path length in bytes.
pub const MAX_COOKIE_PATH_BYTES: usize = 1024;
/// Maximum serialized cookie jar size in bytes (512 KiB).
pub const MAX_COOKIE_JAR_BYTES: usize = 512 * 1024;

/// Fixed extra `yt-dlp` arguments appended only when a temporary session
/// cookie jar is supplied (authenticated runs).
///
/// Recent `yt-dlp` versions require a JavaScript challenge solver for
/// authenticated YouTube extraction. Fetchly enables the supported common
/// JavaScript runtimes (if present on `PATH`; missing runtimes are handled
/// gracefully by `yt-dlp`) and allows `yt-dlp` to use its hash-verified
/// official `yt-dlp/ejs` challenge-solver release asset from GitHub Releases
/// when needed. Public/no-cookie runs never receive these flags.
pub const SESSION_ENGINE_ARGS: [&str; 10] = [
    "--js-runtimes",
    "node",
    "--js-runtimes",
    "bun",
    "--js-runtimes",
    "deno",
    "--js-runtimes",
    "quickjs",
    "--remote-components",
    "ejs:github",
];

/// Static validation failure for a core-supplied session-file path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SessionFileError {
    /// Path is empty.
    #[error("session file path must not be empty")]
    Empty,
    /// Path is not valid Unicode.
    #[error("session file path must be valid Unicode")]
    NotUnicode,
    /// Path contains a control character.
    #[error("session file path must not contain control characters")]
    ControlCharacters,
    /// Path has leading or trailing whitespace.
    #[error("session file path must not have leading or trailing whitespace")]
    SurroundingWhitespace,
    /// Path is relative.
    #[error("session file path must be an absolute path")]
    NotAbsolute,
    /// Path points at the filesystem root.
    #[error("session file path must not be the filesystem root")]
    FilesystemRoot,
    /// Path contains a `..` component.
    #[error("session file path must not contain parent directory segments")]
    ParentTraversal,
    /// Path does not exist.
    #[error("session file does not exist")]
    Missing,
    /// Path exists but is not a regular non-symlink file.
    #[error("session file must be a regular file")]
    NotRegularFile,
    /// Filesystem access failed.
    #[error("session file could not be inspected")]
    Io,
}

impl SessionFileError {
    /// Stable non-sensitive category for logs.
    pub const fn category(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::NotUnicode => "not_unicode",
            Self::ControlCharacters => "control_characters",
            Self::SurroundingWhitespace => "surrounding_whitespace",
            Self::NotAbsolute => "not_absolute",
            Self::FilesystemRoot => "filesystem_root",
            Self::ParentTraversal => "parent_traversal",
            Self::Missing => "missing",
            Self::NotRegularFile => "not_regular_file",
            Self::Io => "io",
        }
    }
}

/// Errors while serializing/creating the temporary session cookie jar.
///
/// Displays contain only static text and never include cookie values or paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CookieJarError {
    /// No cookies were available.
    #[error("no YouTube session cookies are available")]
    NoCookies,
    /// A cookie field was malformed or not a YouTube-domain cookie.
    #[error("a YouTube session cookie was malformed")]
    InvalidCookie,
    /// Too many cookies for one jar.
    #[error("too many YouTube session cookies")]
    TooManyCookies,
    /// Serialized cookie data exceeded the size limit.
    #[error("YouTube session cookie data is too large")]
    TooLarge,
    /// The temporary file could not be created.
    #[error("the temporary session cookie file could not be created")]
    CreateFailed,
    /// The temporary file could not be written.
    #[error("the temporary session cookie file could not be written")]
    WriteFailed,
    /// The app's WebView session cookies could not be read.
    #[error("the app's YouTube session cookies are unavailable")]
    Unavailable,
}

impl CookieJarError {
    /// Stable non-sensitive category for logs.
    pub const fn category(self) -> &'static str {
        match self {
            Self::NoCookies => "no_cookies",
            Self::InvalidCookie => "invalid_cookie",
            Self::TooManyCookies => "too_many_cookies",
            Self::TooLarge => "too_large",
            Self::CreateFailed => "create_failed",
            Self::WriteFailed => "write_failed",
            Self::Unavailable => "unavailable",
        }
    }
}

/// One YouTube session cookie for temporary handoff to `yt-dlp`.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionCookie {
    /// Cookie name.
    pub name: String,
    /// Cookie value (redacted from `Debug`).
    pub value: String,
    /// Cookie domain (typically `.youtube.com`).
    pub domain: String,
    /// Whether the cookie applies to subdomains (`TRUE` in Netscape format).
    pub include_subdomains: bool,
    /// Cookie path (starts with `/`).
    pub path: String,
    /// Whether the cookie is HTTPS-only.
    pub secure: bool,
    /// Whether the cookie is HTTP-only.
    pub http_only: bool,
    /// Unix expiry seconds (`0` for a session cookie).
    pub expires_unix: i64,
}

impl fmt::Debug for SessionCookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionCookie")
            .field("name", &self.name)
            .field("domain", &self.domain)
            .field("path", &self.path)
            .field("value", &"<redacted>")
            .field("secure", &self.secure)
            .field("http_only", &self.http_only)
            .finish()
    }
}

fn valid_youtube_domain(domain: &str) -> bool {
    if domain.is_empty() || domain.len() > MAX_COOKIE_DOMAIN_BYTES {
        return false;
    }
    let bare = domain.strip_prefix('.').unwrap_or(domain);
    if bare.is_empty()
        || !(bare == "youtube.com" || bare.ends_with(".youtube.com"))
        || domain != domain.to_ascii_lowercase()
    {
        return false;
    }
    domain
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        && bare
            .split('.')
            .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'))
}

fn valid_cookie_field(value: &str, max_bytes: usize, allow_empty: bool) -> bool {
    (allow_empty || !value.is_empty())
        && value.len() <= max_bytes
        && !value
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\t' | '\r' | '\n'))
}

fn validate_cookie(cookie: &SessionCookie) -> Result<(), CookieJarError> {
    if !valid_cookie_field(&cookie.name, MAX_COOKIE_NAME_BYTES, false)
        || cookie.name.chars().any(char::is_whitespace)
        || !valid_cookie_field(&cookie.value, MAX_COOKIE_VALUE_BYTES, true)
        || !valid_youtube_domain(&cookie.domain)
        || !cookie.path.starts_with('/')
        || !valid_cookie_field(&cookie.path, MAX_COOKIE_PATH_BYTES, false)
        || cookie.expires_unix < 0
    {
        return Err(CookieJarError::InvalidCookie);
    }
    Ok(())
}

/// Serializes cookies into a deterministic Netscape cookie file string.
///
/// Only `youtube.com` (including subdomains and leading-dot domains) is
/// accepted so non-YouTube session cookies can never be handed to the engine.
pub fn format_netscape_cookie_file(cookies: &[SessionCookie]) -> Result<String, CookieJarError> {
    if cookies.is_empty() {
        return Err(CookieJarError::NoCookies);
    }
    if cookies.len() > MAX_SESSION_COOKIES {
        return Err(CookieJarError::TooManyCookies);
    }

    let mut sorted: Vec<&SessionCookie> = cookies.iter().collect();
    sorted.sort_by(|left, right| {
        (
            left.domain.as_str(),
            left.path.as_str(),
            left.name.as_str(),
            left.value.as_str(),
        )
            .cmp(&(
                right.domain.as_str(),
                right.path.as_str(),
                right.name.as_str(),
                right.value.as_str(),
            ))
    });

    let mut output =
        String::from("# Netscape HTTP Cookie File\n# Fetchly temporary YouTube session jar\n");
    for cookie in sorted {
        validate_cookie(cookie)?;
        output.push_str(if cookie.http_only { "#HttpOnly_" } else { "" });
        output.push_str(&cookie.domain);
        output.push('\t');
        output.push_str(if cookie.include_subdomains {
            "TRUE"
        } else {
            "FALSE"
        });
        output.push('\t');
        output.push_str(&cookie.path);
        output.push('\t');
        output.push_str(if cookie.secure { "TRUE" } else { "FALSE" });
        output.push('\t');
        output.push_str(&cookie.expires_unix.to_string());
        output.push('\t');
        output.push_str(&cookie.name);
        output.push('\t');
        output.push_str(&cookie.value);
        output.push('\n');
        if output.len() > MAX_COOKIE_JAR_BYTES {
            return Err(CookieJarError::TooLarge);
        }
    }
    Ok(output)
}

/// Validates and normalizes a core-supplied temporary cookie file path.
pub fn validate_cookie_file_path(raw: &Path) -> Result<PathBuf, SessionFileError> {
    if raw.as_os_str().is_empty() {
        return Err(SessionFileError::Empty);
    }
    let text = raw.to_str().ok_or(SessionFileError::NotUnicode)?;
    if text.chars().any(char::is_control) {
        return Err(SessionFileError::ControlCharacters);
    }
    if text.trim() != text {
        return Err(SessionFileError::SurroundingWhitespace);
    }
    if !raw.is_absolute() {
        return Err(SessionFileError::NotAbsolute);
    }
    let mut normalized = PathBuf::new();
    for component in raw.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => return Err(SessionFileError::ParentTraversal),
            Component::Normal(part) => normalized.push(part),
        }
    }
    if normalized.parent().is_none() {
        return Err(SessionFileError::FilesystemRoot);
    }
    let metadata = fs::symlink_metadata(&normalized).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            SessionFileError::Missing
        } else {
            SessionFileError::Io
        }
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(SessionFileError::NotRegularFile);
    }
    Ok(normalized)
}

/// RAII temporary Netscape cookie jar handed to `yt-dlp` for one job.
pub struct TemporaryCookieFile {
    path: PathBuf,
}

impl TemporaryCookieFile {
    /// Creates a unique temporary cookie jar containing `cookies`.
    ///
    /// The file is created exclusively with mode `0600` on Unix and removed
    /// automatically on drop.
    pub fn create(cookies: &[SessionCookie]) -> Result<Self, CookieJarError> {
        let contents = format_netscape_cookie_file(cookies)?;
        let path = std::env::temp_dir().join(format!("fetchly-yt-session-{}.txt", Uuid::new_v4()));

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&path)
            .map_err(|_| CookieJarError::CreateFailed)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if file
                .set_permissions(fs::Permissions::from_mode(0o600))
                .is_err()
            {
                drop(file);
                let _ = fs::remove_file(&path);
                return Err(CookieJarError::CreateFailed);
            }
        }
        if file
            .write_all(contents.as_bytes())
            .and_then(|_| file.flush())
            .is_err()
        {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(CookieJarError::WriteFailed);
        }
        Ok(Self { path })
    }

    /// Absolute path passed to `yt-dlp --cookies <path>`.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TemporaryCookieFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Source of the app's own YouTube session cookies.
///
/// Production uses the Tauri WebView cookie store; tests inject fakes.
pub trait YouTubeCookieProvider: Send + Sync {
    /// Loads YouTube-domain cookies from the app's own session.
    fn load_cookies(&self) -> Result<Vec<SessionCookie>, CookieJarError>;
}

struct SessionInner {
    pool: SqlitePool,
    provider: Mutex<Option<Arc<dyn YouTubeCookieProvider>>>,
}

impl SessionInner {
    fn lock_provider(&self) -> MutexGuard<'_, Option<Arc<dyn YouTubeCookieProvider>>> {
        match self.provider.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// Coordinates auth gating and temporary cookie-jar creation for engines.
#[derive(Clone)]
pub struct YouTubeSessionService {
    inner: Arc<SessionInner>,
}

impl YouTubeSessionService {
    /// Creates a session service backed by the shared SQLite pool. No cookie
    /// provider is installed until [`Self::install_cookie_provider`] is called
    /// (production: during Tauri app initialization; tests: when needed).
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            inner: Arc::new(SessionInner {
                pool,
                provider: Mutex::new(None),
            }),
        }
    }

    /// Installs/replaces the source of the app's own YouTube cookies.
    pub fn install_cookie_provider(&self, provider: Arc<dyn YouTubeCookieProvider>) {
        *self.inner.lock_provider() = Some(provider);
    }

    /// Returns a temporary cookie jar only while the non-secret connected flag
    /// is true and at least one valid app-owned YouTube cookie is available.
    ///
    /// All failures are non-fatal for public content: a safe category is
    /// logged and `None` is returned so the engine runs without cookies.
    pub async fn prepare_cookie_file(&self) -> Option<TemporaryCookieFile> {
        let provider = self.inner.lock_provider().clone()?;
        match get_youtube_auth(&self.inner.pool).await {
            Ok(record) if record.connected => {}
            Ok(_) => return None,
            Err(_) => {
                tracing::warn!(category = "database", "failed to read YouTube session gate");
                return None;
            }
        }
        let cookies = match provider.load_cookies() {
            Ok(cookies) => cookies,
            Err(error) => {
                tracing::warn!(
                    category = error.category(),
                    "YouTube session cookies unavailable"
                );
                return None;
            }
        };
        if cookies.is_empty() {
            tracing::debug!("no YouTube session cookies available");
            return None;
        }
        match TemporaryCookieFile::create(&cookies) {
            Ok(file) => Some(file),
            Err(error) => {
                tracing::warn!(
                    category = error.category(),
                    "failed to prepare temporary YouTube session cookie jar"
                );
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::database::initialize_in_memory;
    use crate::repositories::set_youtube_auth;

    fn cookie(name: &str, value: &str) -> SessionCookie {
        SessionCookie {
            name: name.to_owned(),
            value: value.to_owned(),
            domain: ".youtube.com".to_owned(),
            include_subdomains: true,
            path: "/".to_owned(),
            secure: true,
            http_only: true,
            expires_unix: 0,
        }
    }

    struct FakeProvider {
        cookies: Vec<SessionCookie>,
        calls: AtomicUsize,
        fail: bool,
    }

    impl FakeProvider {
        fn new(cookies: Vec<SessionCookie>) -> Self {
            Self {
                cookies,
                calls: AtomicUsize::new(0),
                fail: false,
            }
        }
        fn failing() -> Self {
            Self {
                cookies: Vec::new(),
                calls: AtomicUsize::new(0),
                fail: true,
            }
        }
    }

    impl YouTubeCookieProvider for FakeProvider {
        fn load_cookies(&self) -> Result<Vec<SessionCookie>, CookieJarError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err(CookieJarError::Unavailable)
            } else {
                Ok(self.cookies.clone())
            }
        }
    }

    #[test]
    fn debug_redacts_cookie_values() {
        let debug = format!("{:?}", cookie("SID", "super-secret-value"));
        assert!(debug.contains("SID"));
        assert!(debug.contains("<redacted>"));
        assert!(!debug.contains("super-secret-value"));
    }

    #[test]
    fn netscape_format_is_sorted_and_supports_httponly_session_cookies() {
        let mut other = cookie("PREF", "f1=50000000");
        other.http_only = false;
        other.secure = false;
        let formatted = format_netscape_cookie_file(&[other, cookie("SID", "secret=1")])
            .expect("format cookies");
        assert_eq!(
            formatted,
            "# Netscape HTTP Cookie File\n# Fetchly temporary YouTube session jar\n\
             .youtube.com\tTRUE\t/\tFALSE\t0\tPREF\tf1=50000000\n\
             #HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tSID\tsecret=1\n"
        );
    }

    #[test]
    fn format_rejects_non_youtube_invalid_or_excessive_cookies() {
        assert_eq!(
            format_netscape_cookie_file(&[]),
            Err(CookieJarError::NoCookies)
        );
        let mut bad = cookie("SID", "x");
        bad.domain = ".google.com".into();
        assert_eq!(
            format_netscape_cookie_file(&[bad]),
            Err(CookieJarError::InvalidCookie)
        );
        let bad_value = cookie("SID", "line\nbreak");
        assert_eq!(
            format_netscape_cookie_file(&[bad_value]),
            Err(CookieJarError::InvalidCookie)
        );
        let mut host_only = cookie("SID", "x");
        host_only.domain = "www.youtube.com".into();
        host_only.include_subdomains = false;
        let formatted = format_netscape_cookie_file(&[host_only]).unwrap();
        assert!(formatted.contains("\n#HttpOnly_www.youtube.com\tFALSE\t/\tTRUE\t0\tSID\tx\n"));

        let too_many = vec![cookie("SID", "x"); MAX_SESSION_COOKIES + 1];
        assert_eq!(
            format_netscape_cookie_file(&too_many),
            Err(CookieJarError::TooManyCookies)
        );
    }

    #[test]
    fn temporary_cookie_file_is_private_and_removed_on_drop() {
        let file = TemporaryCookieFile::create(&[cookie("SID", "secret")]).expect("create jar");
        let path = file.path().to_path_buf();
        assert!(path.is_absolute());
        assert!(path.is_file());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tSID\tsecret"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let validated = validate_cookie_file_path(&path).unwrap();
        assert_eq!(validated, path);
        drop(file);
        assert!(!path.exists(), "temporary cookie jar must be deleted");
    }

    #[test]
    fn cookie_file_path_validation_rejects_unsafe_inputs() {
        assert_eq!(
            validate_cookie_file_path(Path::new("")),
            Err(SessionFileError::Empty)
        );
        assert_eq!(
            validate_cookie_file_path(Path::new("relative/cookies.txt")),
            Err(SessionFileError::NotAbsolute)
        );
        assert_eq!(
            validate_cookie_file_path(Path::new("/")),
            Err(SessionFileError::FilesystemRoot)
        );
        assert_eq!(
            validate_cookie_file_path(Path::new("/tmp/../cookies.txt")),
            Err(SessionFileError::ParentTraversal)
        );
        assert_eq!(
            validate_cookie_file_path(Path::new("/tmp/trailing ")),
            Err(SessionFileError::SurroundingWhitespace)
        );
        assert_eq!(
            validate_cookie_file_path(Path::new("/tmp/bad\nname")),
            Err(SessionFileError::ControlCharacters)
        );
        let missing = std::env::temp_dir().join(format!("fetchly-missing-{}.txt", Uuid::new_v4()));
        assert_eq!(
            validate_cookie_file_path(&missing),
            Err(SessionFileError::Missing)
        );
        assert_eq!(
            validate_cookie_file_path(&std::env::temp_dir()),
            Err(SessionFileError::NotRegularFile)
        );
    }

    #[tokio::test]
    async fn session_requires_connected_flag_and_provider() {
        let pool = initialize_in_memory().await.unwrap();
        let service = YouTubeSessionService::new(pool.clone());
        assert!(service.prepare_cookie_file().await.is_none());

        let provider = Arc::new(FakeProvider::new(vec![cookie("SID", "secret")]));
        service.install_cookie_provider(provider.clone());
        assert!(
            service.prepare_cookie_file().await.is_none(),
            "disconnected flag must gate cookie access"
        );
        assert_eq!(provider.calls.load(Ordering::SeqCst), 0);

        set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
            .await
            .unwrap();
        let file = service.prepare_cookie_file().await.expect("cookie jar");
        assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
        let path = file.path().to_path_buf();
        assert!(path.exists());
        drop(file);
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn session_returns_none_safely_on_empty_or_failed_provider() {
        let pool = initialize_in_memory().await.unwrap();
        set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
            .await
            .unwrap();
        let service = YouTubeSessionService::new(pool.clone());
        service.install_cookie_provider(Arc::new(FakeProvider::new(Vec::new())));
        assert!(service.prepare_cookie_file().await.is_none());

        service.install_cookie_provider(Arc::new(FakeProvider::failing()));
        assert!(service.prepare_cookie_file().await.is_none());

        // A malformed provider cookie (control character) fails format safely.
        service.install_cookie_provider(Arc::new(FakeProvider::new(vec![cookie(
            "SID",
            "bad\nvalue",
        )])));
        assert!(service.prepare_cookie_file().await.is_none());
    }
}
