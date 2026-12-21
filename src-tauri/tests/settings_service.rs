//! T-104 integration tests: settings defaults, validation, partial merge, and
//! SQLite persistence across restarts. Tests use temporary/in-memory databases
//! and never touch the network or create the download folder.

use std::path::{Path, PathBuf};

use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::{initialize_app_database, initialize_in_memory};
use fetchly_lib::repositories::{SettingsRepository, SqliteSettingsRepository};
use fetchly_lib::services::{SettingsError, SettingsService};
use fetchly_shared::{AppSettings, FormatPreset, Language, SettingsPatch, Theme};
use serde_json::json;
use uuid::Uuid;

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t104-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create temporary test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn absolute_temp_path(dir: impl AsRef<Path>, name: &str) -> String {
    dir.as_ref().join(name).to_string_lossy().into_owned()
}

#[tokio::test]
async fn defaults_load_and_saved_settings_survive_restart_without_creating_folders() {
    let dir = TestDir::new();
    let paths = AppPaths::from_base_dirs(
        dir.path().join("app-data"),
        dir.path().join("logs"),
        dir.path().join("Downloads"),
    );
    assert!(!paths.app_data_dir().exists());
    assert!(!paths.logs_dir().exists());
    assert!(!paths.default_download_dir().exists());

    let pool = initialize_app_database(paths.app_data_dir()).await.unwrap();
    assert!(
        paths.app_data_dir().exists(),
        "opening SQLite creates the app data directory"
    );
    assert!(
        !paths.logs_dir().exists(),
        "startup must not create the logs directory"
    );
    assert!(
        !paths.default_download_dir().exists(),
        "startup must not create the default download folder"
    );

    let service = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    let defaults = service.load().await.unwrap();
    assert_eq!(defaults, AppSettings::default());
    assert_eq!(
        paths.resolve_download_dir(&defaults),
        dir.path().join("Downloads").join("Fetchly")
    );
    assert!(!paths.default_download_dir().exists());

    let custom_dir = absolute_temp_path(dir.path(), "custom-downloads");
    let yt_dlp_path = absolute_temp_path(dir.path(), "bin/yt-dlp");
    let ffmpeg_path = absolute_temp_path(dir.path(), "bin/ffmpeg");
    let patch = SettingsPatch {
        download_dir: Some(Some(custom_dir.clone())),
        default_quality: Some(FormatPreset::P1080),
        concurrency: Some(3),
        language: Some(Language::En),
        theme: Some(Theme::Dark),
        notifications_enabled: Some(false),
        yt_dlp_path: Some(Some(yt_dlp_path.clone())),
        ffmpeg_path: Some(Some(ffmpeg_path.clone())),
    };
    let saved = service.update(&patch).await.unwrap();
    assert_eq!(saved.download_dir.as_deref(), Some(custom_dir.as_str()));
    assert_eq!(saved.default_quality, FormatPreset::P1080);
    assert_eq!(saved.concurrency, 3);
    assert_eq!(saved.language, Language::En);
    assert_eq!(saved.theme, Theme::Dark);
    assert!(!saved.notifications_enabled);
    assert_eq!(saved.yt_dlp_path.as_deref(), Some(yt_dlp_path.as_str()));
    assert_eq!(saved.ffmpeg_path.as_deref(), Some(ffmpeg_path.as_str()));
    assert_eq!(
        paths.resolve_download_dir(&saved),
        PathBuf::from(&custom_dir)
    );
    assert!(
        !Path::new(&custom_dir).exists(),
        "saving a download directory must not create it"
    );
    assert!(!paths.default_download_dir().exists());
    assert!(!paths.logs_dir().exists());

    // Verify the documented storage key mapping and wire values.
    let stored = service.repository().get_all().await.unwrap();
    assert_eq!(
        stored.get("download_dir").map(String::as_str),
        Some(custom_dir.as_str())
    );
    assert_eq!(
        stored.get("default_quality").map(String::as_str),
        Some("1080p")
    );
    assert_eq!(stored.get("concurrency").map(String::as_str), Some("3"));
    assert_eq!(stored.get("language").map(String::as_str), Some("en"));
    assert_eq!(stored.get("theme").map(String::as_str), Some("dark"));
    assert_eq!(
        stored.get("notifications_enabled").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        stored.get("yt_dlp_path").map(String::as_str),
        Some(yt_dlp_path.as_str())
    );
    assert_eq!(
        stored.get("ffmpeg_path").map(String::as_str),
        Some(ffmpeg_path.as_str())
    );
    pool.close().await;

    // Simulate an app restart on the same database file.
    let reopened_pool = initialize_app_database(paths.app_data_dir()).await.unwrap();
    let reopened = SettingsService::new(SqliteSettingsRepository::new(reopened_pool.clone()));
    assert_eq!(reopened.load().await.unwrap(), saved);
    assert!(!Path::new(&custom_dir).exists());
    assert!(!paths.default_download_dir().exists());
    reopened_pool.close().await;
}

#[tokio::test]
async fn partial_update_merges_fields_and_null_resets_optional_paths() {
    let pool = initialize_in_memory().await.unwrap();
    let service = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));

    // Patch arrives through JSON like the IPC layer: omitted fields stay.
    let patch: SettingsPatch = serde_json::from_value(json!({
        "defaultQuality": "720p",
        "theme": "light",
        "concurrency": 1
    }))
    .unwrap();
    let updated = service.update(&patch).await.unwrap();
    assert_eq!(updated.default_quality, FormatPreset::P720);
    assert_eq!(updated.theme, Theme::Light);
    assert_eq!(updated.concurrency, 1);
    assert_eq!(updated.language, Language::Ar);
    assert!(updated.notifications_enabled);
    assert_eq!(updated.download_dir, None);

    let custom_dir = absolute_temp_path(std::env::temp_dir(), "fetchly-t104-mergetest");
    let yt_dlp_path = "/usr/local/bin/yt-dlp".to_owned();
    let ffmpeg_path = "/usr/bin/ffmpeg".to_owned();
    let patch: SettingsPatch = serde_json::from_value(json!({
        "downloadDir": custom_dir,
        "ytDlpPath": yt_dlp_path,
        "ffmpegPath": ffmpeg_path
    }))
    .unwrap();
    let updated = service.update(&patch).await.unwrap();
    assert_eq!(updated.download_dir.as_deref(), Some(custom_dir.as_str()));
    assert_eq!(updated.yt_dlp_path.as_deref(), Some(yt_dlp_path.as_str()));
    assert_eq!(updated.ffmpeg_path.as_deref(), Some(ffmpeg_path.as_str()));
    assert_eq!(updated.theme, Theme::Light, "previous patch kept");

    // Explicit JSON null clears only the named nullable fields.
    let patch: SettingsPatch = serde_json::from_value(json!({
        "downloadDir": null,
        "ytDlpPath": null
    }))
    .unwrap();
    let updated = service.update(&patch).await.unwrap();
    assert_eq!(updated.download_dir, None);
    assert_eq!(updated.yt_dlp_path, None);
    assert_eq!(
        updated.ffmpeg_path.as_deref(),
        Some(ffmpeg_path.as_str()),
        "untouched nullable field must remain set"
    );
    assert_eq!(updated.theme, Theme::Light);
    let stored = service.repository().get_all().await.unwrap();
    assert!(!stored.contains_key("download_dir"));
    assert!(!stored.contains_key("yt_dlp_path"));
    assert_eq!(
        stored.get("ffmpeg_path").map(String::as_str),
        Some(ffmpeg_path.as_str())
    );
    assert_eq!(service.load().await.unwrap(), updated);

    // Clearing the last optional path removes it too.
    let patch: SettingsPatch = serde_json::from_value(json!({"ffmpegPath": null})).unwrap();
    let updated = service.update(&patch).await.unwrap();
    assert_eq!(updated.ffmpeg_path, None);
    let stored = service.repository().get_all().await.unwrap();
    assert!(!stored.contains_key("ffmpeg_path"));
    assert_eq!(service.load().await.unwrap(), updated);

    // Empty patch is a no-op that returns current settings.
    assert_eq!(
        service.update(&SettingsPatch::default()).await.unwrap(),
        updated
    );
    pool.close().await;
}

#[tokio::test]
async fn invalid_settings_are_rejected_and_nothing_is_saved() {
    let pool = initialize_in_memory().await.unwrap();
    let service = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    let custom_dir = absolute_temp_path(std::env::temp_dir(), "fetchly-t104-invalid-test");
    let baseline = service
        .update(&SettingsPatch {
            download_dir: Some(Some(custom_dir.clone())),
            concurrency: Some(3),
            theme: Some(Theme::Dark),
            ..SettingsPatch::default()
        })
        .await
        .unwrap();

    // A patch that mixes a valid field with an invalid one is rejected whole.
    let error = service
        .update(&SettingsPatch {
            concurrency: Some(4),
            theme: Some(Theme::Light),
            ..SettingsPatch::default()
        })
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        SettingsError::InvalidSetting {
            field: "concurrency",
            ..
        }
    ));
    assert_eq!(error.field(), Some("concurrency"));
    assert_eq!(service.load().await.unwrap(), baseline);

    for concurrency in [0, 4, 255] {
        let mut invalid = baseline.clone();
        invalid.concurrency = concurrency;
        assert!(matches!(
            service.save(&invalid).await,
            Err(SettingsError::InvalidSetting {
                field: "concurrency",
                ..
            })
        ));
    }

    let invalid_paths = [
        ("relative/path", "download_dir"),
        ("", "download_dir"),
        ("   ", "download_dir"),
        ("/", "download_dir"),
        (" /tmp/fetchly-leading-space", "download_dir"),
        ("/tmp/fetchly\0nul", "download_dir"),
    ];
    for (path, expected_field) in invalid_paths {
        let mut invalid = baseline.clone();
        invalid.download_dir = Some(path.to_owned());
        match service.save(&invalid).await {
            Err(SettingsError::InvalidSetting { field, .. }) => {
                assert_eq!(field, expected_field, "path {path:?}");
            }
            other => panic!("expected validation error for {path:?}, got {other:?}"),
        }
        let mut invalid_patch = SettingsPatch {
            theme: Some(Theme::Light),
            ..SettingsPatch::default()
        };
        invalid_patch.download_dir = Some(Some(path.to_owned()));
        assert!(matches!(
            service.update(&invalid_patch).await,
            Err(SettingsError::InvalidSetting {
                field: "download_dir",
                ..
            })
        ));
    }

    for relative in ["yt-dlp", "ffmpeg"] {
        let mut invalid = baseline.clone();
        if relative == "yt-dlp" {
            invalid.yt_dlp_path = Some(relative.to_owned());
        } else {
            invalid.ffmpeg_path = Some(relative.to_owned());
        }
        assert!(matches!(
            service.save(&invalid).await,
            Err(SettingsError::InvalidSetting { .. })
        ));
    }

    // Nothing from the rejected updates reached the database.
    assert_eq!(service.load().await.unwrap(), baseline);
    let stored = service.repository().get_all().await.unwrap();
    assert_eq!(
        stored.get("theme").map(String::as_str),
        Some("dark"),
        "valid companion field from a rejected patch must not be saved"
    );
    assert_eq!(
        stored.get("download_dir").map(String::as_str),
        Some(custom_dir.as_str())
    );
    assert_eq!(stored.get("yt_dlp_path"), None);
    pool.close().await;
}

#[tokio::test]
async fn save_replaces_all_known_keys_and_corrupt_stored_values_fall_back_to_defaults() {
    let pool = initialize_in_memory().await.unwrap();
    let service = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));

    // Start with corrupt values written directly to the table.
    for (key, value) in [
        ("download_dir", "relative/path"),
        ("default_quality", "8k"),
        ("concurrency", "9"),
        ("language", "fr"),
        ("theme", "sepia"),
        ("notifications_enabled", "maybe"),
        ("yt_dlp_path", "/"),
        ("ffmpeg_path", "  "),
        ("unknown_future_key", "kept"),
    ] {
        service.repository().set(key, value).await.unwrap();
    }
    assert_eq!(service.load().await.unwrap(), AppSettings::default());

    // A valid update rewrites every known key with valid values.
    let updated = service
        .update(&SettingsPatch {
            theme: Some(Theme::Light),
            ..SettingsPatch::default()
        })
        .await
        .unwrap();
    let expected = AppSettings {
        theme: Theme::Light,
        ..AppSettings::default()
    };
    assert_eq!(updated, expected);
    let stored = service.repository().get_all().await.unwrap();
    assert_eq!(
        stored.get("default_quality").map(String::as_str),
        Some("best")
    );
    assert_eq!(stored.get("concurrency").map(String::as_str), Some("2"));
    assert_eq!(stored.get("language").map(String::as_str), Some("ar"));
    assert_eq!(stored.get("theme").map(String::as_str), Some("light"));
    assert_eq!(
        stored.get("notifications_enabled").map(String::as_str),
        Some("true")
    );
    assert!(!stored.contains_key("download_dir"));
    assert!(!stored.contains_key("yt_dlp_path"));
    assert!(!stored.contains_key("ffmpeg_path"));
    assert_eq!(
        stored.get("unknown_future_key").map(String::as_str),
        Some("kept"),
        "unrelated/unknown keys are preserved"
    );

    // Saving a full custom value writes all eight keys, then saving defaults
    // removes only the optional path keys.
    let full = AppSettings {
        download_dir: Some(absolute_temp_path(
            std::env::temp_dir(),
            "fetchly-t104-save-test",
        )),
        default_quality: FormatPreset::AudioM4a,
        concurrency: 1,
        language: Language::En,
        theme: Theme::Dark,
        notifications_enabled: false,
        yt_dlp_path: Some("/opt/yt-dlp".to_owned()),
        ffmpeg_path: Some("/opt/ffmpeg".to_owned()),
    };
    service.save(&full).await.unwrap();
    assert_eq!(service.load().await.unwrap(), full);
    assert_eq!(service.repository().get_all().await.unwrap().len(), 9);

    service.save(&AppSettings::default()).await.unwrap();
    let stored = service.repository().get_all().await.unwrap();
    assert_eq!(stored.len(), 6);
    assert_eq!(service.load().await.unwrap(), AppSettings::default());
    pool.close().await;
}
