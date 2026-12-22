//! Local library item DTOs.

use serde::{Deserialize, Serialize};

/// Availability of the local file backing a library record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum LibraryItemStatus {
    /// The file exists and can be played locally.
    #[default]
    Available,
    /// The recorded file is missing on disk; the record is kept so the user
    /// sees what happened and can remove it explicitly.
    Missing,
}

/// A completed download indexed in the local library.
///
/// `file_path` is a core-managed absolute path. The UI references items by
/// `id` (the core resolves the local playback URL from this record ID) and
/// must not accept paths from the user or display raw system paths by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryItem {
    /// Stable library record identifier (UUID).
    pub id: String,
    /// Originating download job ID; `None` if the job record was removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_id: Option<String>,
    /// YouTube video ID.
    pub video_id: String,
    /// YouTube playlist ID when the item came from a playlist download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_id: Option<String>,
    /// YouTube playlist title when known (resolved from the playlist
    /// metadata); `None` for single-video items or when no title was stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_title: Option<String>,
    /// 1-based original playlist index; `None` for single-video downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_index: Option<u32>,
    /// Video title; empty string if unavailable.
    #[serde(default)]
    pub title: String,
    /// Channel/uploader name; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Duration in whole seconds; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<u32>,
    /// Verified absolute path to the local file (core-managed).
    pub file_path: String,
    /// File size in bytes; 0 when unknown/not yet measured.
    #[serde(default)]
    pub file_size_bytes: u64,
    /// Whether the file is currently available on disk.
    #[serde(default)]
    pub status: LibraryItemStatus,
    /// Quality label shown in the library (for example `720p` or `audioM4a`);
    /// `None` for legacy/unknown rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    /// Container/format extension returned by the engine (for example `mp4`
    /// or `m4a`); `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Completion/download time (UTC ISO-8601); empty string if omitted.
    #[serde(default)]
    pub downloaded_at: String,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample_item() -> LibraryItem {
        LibraryItem {
            id: "lib-1".into(),
            download_id: Some("job-1".into()),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: Some("PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz".into()),
            playlist_title: Some("Example playlist".into()),
            playlist_index: Some(1),
            title: "Example video".into(),
            channel: Some("Example channel".into()),
            duration_seconds: Some(213),
            file_path: "/downloads/Example [PL1]/001 - Example [dQw4w9WgXcQ].mp4".into(),
            file_size_bytes: 21_082_324,
            status: LibraryItemStatus::Available,
            quality: Some("720p".into()),
            format: Some("mp4".into()),
            downloaded_at: "2026-12-21T00:00:00Z".into(),
        }
    }

    #[test]
    fn library_item_roundtrips_with_camel_case() {
        let item = sample_item();
        let value = serde_json::to_value(&item).unwrap();
        assert_eq!(value["downloadId"], "job-1");
        assert_eq!(value["playlistTitle"], "Example playlist");
        assert_eq!(value["playlistIndex"], 1);
        assert_eq!(value["fileSizeBytes"], 21_082_324);
        assert_eq!(value["status"], "available");
        assert_eq!(value["downloadedAt"], "2026-12-21T00:00:00Z");
        assert_eq!(serde_json::from_value::<LibraryItem>(value).unwrap(), item);
    }

    #[test]
    fn library_item_tolerates_missing_optional_fields_and_extra_fields() {
        let sparse: LibraryItem = serde_json::from_value(json!({
            "id": "lib-2",
            "videoId": "dQw4w9WgXcQ",
            "filePath": "/downloads/video.mp4",
            "externalField": "ignored"
        }))
        .unwrap();
        assert_eq!(sparse.download_id, None);
        assert_eq!(sparse.playlist_id, None);
        assert_eq!(sparse.playlist_title, None);
        assert_eq!(sparse.playlist_index, None);
        assert_eq!(sparse.title, "");
        assert_eq!(sparse.channel, None);
        assert_eq!(sparse.file_size_bytes, 0);
        assert_eq!(sparse.status, LibraryItemStatus::Available);
        assert_eq!(sparse.quality, None);
        assert_eq!(sparse.format, None);
        assert_eq!(sparse.downloaded_at, "");
    }

    #[test]
    fn library_status_serializes_available_and_missing() {
        assert_eq!(
            serde_json::to_value(LibraryItemStatus::Available).unwrap(),
            "available"
        );
        assert_eq!(
            serde_json::to_value(LibraryItemStatus::Missing).unwrap(),
            "missing"
        );
        let missing: LibraryItemStatus = serde_json::from_value(json!("missing")).unwrap();
        assert_eq!(missing, LibraryItemStatus::Missing);
    }
}
