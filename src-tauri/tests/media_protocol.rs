//! Offline integration tests for T-502 local media protocol: protocol-safe
//! request routing, library-record lookup, download-root containment
//! (including symlink escapes), HTTP `GET`/`HEAD`/`Range` semantics, error
//! sanitization, and large-file Range reads. Tests use temporary folders and
//! in-memory SQLite; no test touches the network or invokes real
//! `yt-dlp`/`FFmpeg`.

use std::fs;
use std::path::{Path, PathBuf};

use fetchly_lib::database::initialize_in_memory;
use fetchly_lib::media_protocol::{
    MAX_LIBRARY_ID_LENGTH, MEDIA_SCHEME, MediaUrlPlatform, handle_media_request, media_item_url,
    media_item_url_for,
};
use fetchly_lib::repositories::{LibraryRepository, SqliteLibraryRepository};
use fetchly_shared::{LibraryItem, LibraryItemStatus};
use sqlx::SqlitePool;
use tauri::http::header::RANGE;
use tauri::http::{HeaderValue, Method, Request, Response, StatusCode};
use uuid::Uuid;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t502-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).expect("create temporary test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

async fn repository() -> (SqlitePool, SqliteLibraryRepository) {
    let pool = initialize_in_memory()
        .await
        .expect("initialize in-memory test database");
    let repo = SqliteLibraryRepository::new(pool.clone());
    (pool, repo)
}

fn write_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent directories");
    }
    fs::write(path, bytes).expect("write test file");
}

async fn insert_item(
    repo: &SqliteLibraryRepository,
    id: &str,
    file_path: &str,
    status: LibraryItemStatus,
) {
    let item = LibraryItem {
        id: id.to_owned(),
        download_id: None,
        video_id: "dQw4w9WgXcQ".to_owned(),
        playlist_id: None,
        playlist_title: None,
        playlist_index: None,
        title: "Test item".to_owned(),
        channel: None,
        duration_seconds: Some(10),
        file_path: file_path.to_owned(),
        file_size_bytes: 0,
        status,
        quality: Some("720p".to_owned()),
        format: Some("mp4".to_owned()),
        downloaded_at: "2026-12-21T00:00:00Z".to_owned(),
    };
    repo.insert(&item).await.expect("insert library item");
}

fn root_path(temp: &TempDir) -> PathBuf {
    let root = temp.path().join("downloads");
    fs::create_dir_all(&root).expect("create download root");
    root
}

fn unix_uri(id: &str) -> String {
    format!("fetchly-media://localhost/item/{id}")
}

fn windows_uri(id: &str) -> String {
    format!("http://fetchly-media.localhost/item/{id}")
}

fn request(method: Method, uri: &str) -> Request<Vec<u8>> {
    Request::builder()
        .method(method)
        .uri(uri)
        .body(Vec::new())
        .expect("build test request")
}

fn range_request(method: Method, uri: &str, range: &str) -> Request<Vec<u8>> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header(RANGE, range)
        .body(Vec::new())
        .expect("build range test request")
}

fn header<'a>(response: &'a Response<Vec<u8>>, name: &str) -> &'a str {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_else(|| panic!("expected header {name} in {:?}", response.headers()))
}

fn header_opt<'a>(response: &'a Response<Vec<u8>>, name: &str) -> Option<&'a str> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
}

fn assert_no_path_leak(response: &Response<Vec<u8>>, sensitive: &[&str]) {
    let body = String::from_utf8_lossy(response.body());
    for value in sensitive {
        assert!(!body.contains(value), "error body must not leak {value:?}");
    }
    for (name, value) in response.headers() {
        let text = value.to_str().unwrap_or("");
        for sensitive_value in sensitive {
            assert!(
                !text.contains(sensitive_value),
                "error header {name} must not leak {sensitive_value:?}"
            );
        }
    }
}

#[tokio::test]
async fn get_and_head_serve_exact_bytes_with_safe_headers() {
    let temp = TempDir::new("get-head");
    let root = root_path(&temp);
    let bytes = b"0123456789abcdef";
    let file = root.join("Example [dQw4w9WgXcQ].mp4");
    write_file(&file, bytes);
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "lib-1",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    for uri in [unix_uri("lib-1"), windows_uri("lib-1")] {
        let response = handle_media_request(&repo, &root, &request(Method::GET, &uri)).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(header(&response, "content-type"), "video/mp4");
        assert_eq!(header(&response, "content-length"), "16");
        assert_eq!(header(&response, "accept-ranges"), "bytes");
        assert_eq!(header_opt(&response, "content-range"), None);
        assert_eq!(response.body().as_slice(), bytes);
    }

    let response =
        handle_media_request(&repo, &root, &request(Method::HEAD, &unix_uri("lib-1"))).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "content-type"), "video/mp4");
    assert_eq!(header(&response, "content-length"), "16");
    assert_eq!(header(&response, "accept-ranges"), "bytes");
    assert_eq!(header_opt(&response, "content-range"), None);
    assert!(response.body().is_empty());

    pool.close().await;
}

#[tokio::test]
async fn content_type_is_derived_from_extension() {
    let temp = TempDir::new("mime");
    let root = root_path(&temp);
    let (pool, repo) = repository().await;

    let cases = [
        ("clip.m4a", "audio/mp4"),
        ("clip.webm", "video/webm"),
        ("clip.mov", "video/quicktime"),
        ("clip.mkv", "video/x-matroska"),
        ("clip.mp3", "audio/mpeg"),
        ("clip.bin", "application/octet-stream"),
        ("no-extension", "application/octet-stream"),
    ];
    for (index, (name, expected)) in cases.iter().enumerate() {
        let id = format!("mime-{index}");
        let file = root.join(name);
        write_file(&file, b"abc");
        insert_item(
            &repo,
            &id,
            &file.to_string_lossy(),
            LibraryItemStatus::Available,
        )
        .await;
        let response =
            handle_media_request(&repo, &root, &request(Method::HEAD, &unix_uri(&id))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            header(&response, "content-type"),
            *expected,
            "unexpected content type for {name}"
        );
    }

    pool.close().await;
}

#[tokio::test]
async fn range_requests_return_partial_content_with_exact_headers() {
    let temp = TempDir::new("ranges");
    let root = root_path(&temp);
    let bytes = b"0123456789abcdef";
    let file = root.join("video.mp4");
    write_file(&file, bytes);
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "range-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    let cases: [(&str, &[u8], &str); 7] = [
        ("bytes=0-3", b"0123", "bytes 0-3/16"),
        ("bytes=4-7", b"4567", "bytes 4-7/16"),
        ("bytes=12-", b"cdef", "bytes 12-15/16"),
        ("bytes=-4", b"cdef", "bytes 12-15/16"),
        ("bytes=-100", bytes.as_slice(), "bytes 0-15/16"),
        ("bytes=10-999", b"abcdef", "bytes 10-15/16"),
        ("bytes=0-0", b"0", "bytes 0-0/16"),
    ];
    for (range, expected_body, expected_content_range) in cases {
        let response = handle_media_request(
            &repo,
            &root,
            &range_request(Method::GET, &unix_uri("range-item"), range),
        )
        .await;
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT, "{range}");
        assert_eq!(header(&response, "content-type"), "video/mp4", "{range}");
        assert_eq!(header(&response, "accept-ranges"), "bytes", "{range}");
        assert_eq!(
            header(&response, "content-range"),
            expected_content_range,
            "{range}"
        );
        assert_eq!(
            header(&response, "content-length"),
            expected_body.len().to_string(),
            "{range}"
        );
        assert_eq!(response.body().as_slice(), expected_body, "{range}");
    }

    let response = handle_media_request(
        &repo,
        &root,
        &range_request(Method::HEAD, &windows_uri("range-item"), "bytes=2-4"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(header(&response, "content-range"), "bytes 2-4/16");
    assert_eq!(header(&response, "content-length"), "3");
    assert_eq!(header(&response, "accept-ranges"), "bytes");
    assert_eq!(header(&response, "content-type"), "video/mp4");
    assert!(response.body().is_empty());

    pool.close().await;
}

#[tokio::test]
async fn invalid_or_unsatisfiable_ranges_return_416() {
    let temp = TempDir::new("bad-ranges");
    let root = root_path(&temp);
    let file = root.join("video.mp4");
    write_file(&file, b"0123456789abcdef");
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "bad-range-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    for range in [
        "bytes=16-",
        "bytes=999-1000",
        "bytes=-0",
        "bytes=8-3",
        "bytes=abc",
        "bytes=0",
        "items=0-1",
        "bytes=0-1,4-5",
        "bytes=--1",
        "bytes=",
        "bytes=0 - 1",
    ] {
        for method in [Method::GET, Method::HEAD] {
            let response = handle_media_request(
                &repo,
                &root,
                &range_request(method, &unix_uri("bad-range-item"), range),
            )
            .await;
            assert_eq!(
                response.status(),
                StatusCode::RANGE_NOT_SATISFIABLE,
                "{range}"
            );
            assert_eq!(header(&response, "content-range"), "bytes */16", "{range}");
            assert_eq!(header(&response, "accept-ranges"), "bytes", "{range}");
            assert_eq!(header(&response, "content-length"), "0", "{range}");
            assert!(response.body().is_empty(), "{range}");
        }
    }

    // Multiple `Range` headers are treated as multi-range and rejected.
    let mut multi = request(Method::GET, &unix_uri("bad-range-item"));
    multi
        .headers_mut()
        .append(RANGE, "bytes=0-1".parse().unwrap());
    multi
        .headers_mut()
        .append(RANGE, "bytes=2-3".parse().unwrap());
    let response = handle_media_request(&repo, &root, &multi).await;
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(header(&response, "content-range"), "bytes */16");
    assert!(response.body().is_empty());

    // Non-UTF-8 header bytes are rejected as a malformed range without panicking.
    let mut opaque = request(Method::GET, &unix_uri("bad-range-item"));
    opaque
        .headers_mut()
        .append(RANGE, HeaderValue::from_bytes(b"bytes=\xff").unwrap());
    let response = handle_media_request(&repo, &root, &opaque).await;
    assert_eq!(response.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(header(&response, "content-range"), "bytes */16");
    assert!(response.body().is_empty());

    pool.close().await;
}

#[tokio::test]
async fn empty_file_responses_are_safe() {
    let temp = TempDir::new("empty");
    let root = root_path(&temp);
    let file = root.join("empty.mp4");
    write_file(&file, b"");
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "empty-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    for method in [Method::GET, Method::HEAD] {
        let response =
            handle_media_request(&repo, &root, &request(method, &unix_uri("empty-item"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(header(&response, "content-length"), "0");
        assert_eq!(header(&response, "accept-ranges"), "bytes");
        assert_eq!(header(&response, "content-type"), "video/mp4");
        assert!(response.body().is_empty());
    }

    for range in ["bytes=0-0", "bytes=-1", "bytes=0-"] {
        let response = handle_media_request(
            &repo,
            &root,
            &range_request(Method::GET, &unix_uri("empty-item"), range),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::RANGE_NOT_SATISFIABLE,
            "{range}"
        );
        assert_eq!(header(&response, "content-range"), "bytes */0", "{range}");
        assert_eq!(header(&response, "accept-ranges"), "bytes", "{range}");
        assert!(response.body().is_empty(), "{range}");
    }

    pool.close().await;
}

#[tokio::test]
async fn unknown_missing_and_removed_items_return_404() {
    let temp = TempDir::new("missing");
    let root = root_path(&temp);
    let existing = root.join("exists.mp4");
    write_file(&existing, b"data");
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "missing-status",
        &existing.to_string_lossy(),
        LibraryItemStatus::Missing,
    )
    .await;
    insert_item(
        &repo,
        "gone-file",
        &root.join("gone.mp4").to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    for id in ["unknown-id", "missing-status", "gone-file"] {
        let response =
            handle_media_request(&repo, &root, &request(Method::GET, &unix_uri(id))).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{id}");
        assert!(response.body().is_empty());
        assert_no_path_leak(
            &response,
            &[&root.to_string_lossy(), &existing.to_string_lossy()],
        );
    }

    pool.close().await;
}

#[tokio::test]
async fn tampered_or_outside_paths_are_forbidden_without_leaking_paths() {
    let temp = TempDir::new("containment");
    let root = root_path(&temp);
    let outside_dir = temp.path().join("outside");
    fs::create_dir_all(&outside_dir).unwrap();
    let outside_file = outside_dir.join("secret.mp4");
    write_file(&outside_file, b"secret");
    let sibling_dir = temp.path().join("downloads-evil");
    fs::create_dir_all(&sibling_dir).unwrap();
    let sibling_file = sibling_dir.join("secret.mp4");
    write_file(&sibling_file, b"secret");
    let inside_dir = root.join("nested");
    fs::create_dir_all(&inside_dir).unwrap();
    let inside_file = inside_dir.join("good.mp4");
    write_file(&inside_file, b"good");
    let (pool, repo) = repository().await;

    let cases = [
        ("outside", outside_file.to_string_lossy().into_owned()),
        ("relative", "nested/good.mp4".to_owned()),
        (
            "parent-dir",
            format!("{}/../outside/secret.mp4", root.display()),
        ),
        (
            "sibling-prefix",
            sibling_file.to_string_lossy().into_owned(),
        ),
        ("control-char", format!("{}/bad\nname.mp4", root.display())),
        ("directory", inside_dir.to_string_lossy().into_owned()),
        ("root-itself", root.to_string_lossy().into_owned()),
    ];
    for (index, (label, path)) in cases.iter().enumerate() {
        // Use a stable ID so the failure is attributable in test output.
        let id = format!("bad-path-{index}");
        if label == &"relative" {
            // Ensure a relative-looking path even if a same-named file exists
            // in the process working directory is still rejected.
            write_file(&temp.path().join("nested/good.mp4"), b"outside-cwd");
        }
        insert_item(&repo, &id, path, LibraryItemStatus::Available).await;
        let response =
            handle_media_request(&repo, &root, &request(Method::GET, &unix_uri(&id))).await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{label}: {path}");
        assert!(response.body().is_empty(), "{label}");
        assert_no_path_leak(
            &response,
            &[
                &root.to_string_lossy(),
                &outside_file.to_string_lossy(),
                &sibling_file.to_string_lossy(),
                &temp.path().to_string_lossy(),
            ],
        );
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let link = root.join("escape-link.mp4");
        symlink(&outside_file, &link).expect("create symlink escaping root");
        insert_item(
            &repo,
            "symlink-escape",
            &link.to_string_lossy(),
            LibraryItemStatus::Available,
        )
        .await;
        let response = handle_media_request(
            &repo,
            &root,
            &request(Method::GET, &unix_uri("symlink-escape")),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(response.body().is_empty());
        assert_no_path_leak(
            &response,
            &[&root.to_string_lossy(), &outside_file.to_string_lossy()],
        );

        let link_dir = root.join("escape-dir");
        symlink(&outside_dir, &link_dir).expect("create symlink directory escaping root");
        let nested_escape = link_dir.join("secret.mp4");
        insert_item(
            &repo,
            "symlink-dir-escape",
            &nested_escape.to_string_lossy(),
            LibraryItemStatus::Available,
        )
        .await;
        let response = handle_media_request(
            &repo,
            &root,
            &request(Method::GET, &unix_uri("symlink-dir-escape")),
        )
        .await;
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert!(response.body().is_empty());
        assert_no_path_leak(
            &response,
            &[&root.to_string_lossy(), &outside_file.to_string_lossy()],
        );
    }

    // A symlink that stays inside the root resolves to a regular file inside
    // the canonical root and remains serveable.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let internal_link = root.join("internal-link.mp4");
        symlink(&inside_file, &internal_link).expect("create internal symlink");
        insert_item(
            &repo,
            "symlink-inside",
            &internal_link.to_string_lossy(),
            LibraryItemStatus::Available,
        )
        .await;
        let response = handle_media_request(
            &repo,
            &root,
            &request(Method::GET, &unix_uri("symlink-inside")),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.body().as_slice(), b"good");
    }

    pool.close().await;
}

#[tokio::test]
async fn malformed_routes_queries_and_ids_are_rejected_without_leaking() {
    let temp = TempDir::new("routes");
    let root = root_path(&temp);
    let file = root.join("video.mp4");
    write_file(&file, b"data");
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "route-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    let not_found_uris = [
        "fetchly-media://localhost/".to_owned(),
        "fetchly-media://localhost/other/route-item".to_owned(),
        "fetchly-media://localhost/asset/route-item".to_owned(),
    ];
    for uri in &not_found_uris {
        let response = handle_media_request(&repo, &root, &request(Method::GET, uri)).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        assert!(response.body().is_empty());
        assert_no_path_leak(&response, &[&root.to_string_lossy()]);
    }

    let long_id = "a".repeat(MAX_LIBRARY_ID_LENGTH + 1);
    let bad_request_uris = [
        "fetchly-media://localhost/item/".to_owned(),
        "fetchly-media://localhost/item/route-item/extra".to_owned(),
        "fetchly-media://localhost/item/route-item?path=/etc/passwd".to_owned(),
        "fetchly-media://localhost/item/route-item?".to_owned(),
        "fetchly-media://localhost/item/..".to_owned(),
        "fetchly-media://localhost/item/..%2f..%2fsecret".to_owned(),
        "fetchly-media://localhost/item/route-item%5c..%5csecret".to_owned(),
        "fetchly-media://localhost/item/route%00item".to_owned(),
        "fetchly-media://localhost/item/bad@id".to_owned(),
        "fetchly-media://localhost/item/bad%20id".to_owned(),
        format!("fetchly-media://localhost/item/{long_id}"),
    ];
    for uri in &bad_request_uris {
        let response = handle_media_request(&repo, &root, &request(Method::GET, uri)).await;
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "expected 400 for {uri}"
        );
        assert!(response.body().is_empty(), "{uri}");
        assert_no_path_leak(&response, &[&root.to_string_lossy()]);
    }

    // A syntactically valid but unknown ID returns 404 (not 400/500).
    let response = handle_media_request(
        &repo,
        &root,
        &request(Method::GET, &unix_uri("unknown-valid-id")),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(response.body().is_empty());

    pool.close().await;
}

#[tokio::test]
async fn non_get_head_methods_return_405_with_allow_header() {
    let temp = TempDir::new("methods");
    let root = root_path(&temp);
    let file = root.join("video.mp4");
    write_file(&file, b"data");
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "method-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    for method in [
        Method::POST,
        Method::PUT,
        Method::DELETE,
        Method::PATCH,
        Method::OPTIONS,
    ] {
        let response = handle_media_request(
            &repo,
            &root,
            &request(method.clone(), &unix_uri("method-item")),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method}"
        );
        assert_eq!(header(&response, "allow"), "GET, HEAD", "{method}");
        assert_eq!(header(&response, "content-length"), "0");
        assert!(response.body().is_empty());
    }

    // Even malformed paths are rejected with 405 when the method is disabled.
    let response = handle_media_request(
        &repo,
        &root,
        &request(Method::DELETE, "fetchly-media://localhost/other"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);

    pool.close().await;
}

#[tokio::test]
async fn large_file_range_reads_only_requested_bytes() {
    let temp = TempDir::new("large");
    let root = root_path(&temp);
    let size = 2 * 1024 * 1024usize;
    let data: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
    let file = root.join("large.mp4");
    write_file(&file, &data);
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "large-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    let start = 1_048_576usize;
    let length = 16usize;
    let response = handle_media_request(
        &repo,
        &root,
        &range_request(
            Method::GET,
            &unix_uri("large-item"),
            &format!("bytes={start}-{}", start + length - 1),
        ),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().len(), length);
    assert_eq!(response.body().as_slice(), &data[start..start + length]);
    assert_eq!(header(&response, "content-length"), "16");
    assert_eq!(
        header(&response, "content-range"),
        format!("bytes {start}-{}/{size}", start + length - 1)
    );

    let suffix = 64usize;
    let response = handle_media_request(
        &repo,
        &root,
        &range_request(Method::GET, &unix_uri("large-item"), "bytes=-64"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.body().len(), suffix);
    assert_eq!(response.body().as_slice(), &data[size - suffix..]);
    assert_eq!(
        header(&response, "content-range"),
        format!("bytes {}-{}/{size}", size - suffix, size - 1)
    );

    let response =
        handle_media_request(&repo, &root, &request(Method::GET, &unix_uri("large-item"))).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(header(&response, "content-length"), size.to_string());
    assert_eq!(response.body().as_slice(), data.as_slice());

    pool.close().await;
}

#[tokio::test]
async fn database_failure_returns_500_without_details() {
    let temp = TempDir::new("db-failure");
    let root = root_path(&temp);
    let file = root.join("video.mp4");
    write_file(&file, b"data");
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "db-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;
    pool.close().await;

    let response =
        handle_media_request(&repo, &root, &request(Method::GET, &unix_uri("db-item"))).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(response.body().is_empty());
    assert_no_path_leak(
        &response,
        &[
            &root.to_string_lossy(),
            &file.to_string_lossy(),
            "database",
            "SQLite",
        ],
    );
}

#[tokio::test]
async fn invalid_or_missing_root_is_handled_without_serving_files() {
    let temp = TempDir::new("root-errors");
    let root = root_path(&temp);
    let file = root.join("video.mp4");
    write_file(&file, b"data");
    let (pool, repo) = repository().await;
    insert_item(
        &repo,
        "root-item",
        &file.to_string_lossy(),
        LibraryItemStatus::Available,
    )
    .await;

    let relative_root = Path::new("relative/root");
    let response = handle_media_request(
        &repo,
        relative_root,
        &request(Method::GET, &unix_uri("root-item")),
    )
    .await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(response.body().is_empty());

    // A record whose stored path is outside a (missing) configured root is
    // still a containment violation, not a file lookup in the old root.
    let missing_root = temp.path().join("does-not-exist");
    let response = handle_media_request(
        &repo,
        &missing_root,
        &request(Method::GET, &unix_uri("root-item")),
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(response.body().is_empty());
    assert_no_path_leak(&response, &[&missing_root.to_string_lossy()]);

    pool.close().await;
}

#[test]
fn media_url_helper_maps_platform_forms() {
    assert_eq!(MEDIA_SCHEME, "fetchly-media");
    assert_eq!(MAX_LIBRARY_ID_LENGTH, 64);

    assert_eq!(
        media_item_url_for(MediaUrlPlatform::Unix, "lib-1").as_deref(),
        Some("fetchly-media://localhost/item/lib-1")
    );
    assert_eq!(
        media_item_url_for(MediaUrlPlatform::Windows, "lib-1").as_deref(),
        Some("http://fetchly-media.localhost/item/lib-1")
    );
    assert_eq!(media_item_url_for(MediaUrlPlatform::Unix, ""), None);
    assert_eq!(
        media_item_url_for(MediaUrlPlatform::Unix, "../escape"),
        None
    );
    assert_eq!(media_item_url_for(MediaUrlPlatform::Windows, "a/b"), None);

    let expected = if cfg!(any(target_os = "windows", target_os = "android")) {
        "http://fetchly-media.localhost/item/7f3a7c6e-2b5d-4f1a-9d0b-5c8e9a1b2c3d"
    } else {
        "fetchly-media://localhost/item/7f3a7c6e-2b5d-4f1a-9d0b-5c8e9a1b2c3d"
    };
    assert_eq!(
        media_item_url("7f3a7c6e-2b5d-4f1a-9d0b-5c8e9a1b2c3d").as_deref(),
        Some(expected)
    );
}
