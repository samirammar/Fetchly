//! Fixed Tauri event names and serializable event payload wrappers.
//!
//! Event names are part of the UI/core contract (T-105/T-302/T-402) and must
//! not change without updating both sides.

use serde::{Deserialize, Serialize};

use crate::auth::YouTubeAuthStatus;
use crate::download::{DownloadJob, DownloadStage, PlaylistSummary};

/// Fired frequently while a job is downloading/muxing (throttled by T-303).
pub const EVENT_DOWNLOAD_PROGRESS: &str = "download://progress";
/// Fired whenever a job's lifecycle state or persisted summary changes.
pub const EVENT_DOWNLOAD_STATE: &str = "download://state";
/// Fired when a playlist download group's aggregate summary changes.
pub const EVENT_PLAYLIST_SUMMARY: &str = "playlist://summary";
/// Fired when the optional local YouTube authentication status changes.
pub const EVENT_YOUTUBE_AUTH_STATE: &str = "youtube://auth";

/// Payload for [`EVENT_DOWNLOAD_PROGRESS`].
///
/// All numeric progress fields are optional because the engine may report
/// `NA`/unknown values; `None` means indeterminate instead of zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    /// Job these progress values belong to.
    pub job_id: String,
    /// Overall fraction in `[0.0, 1.0]`; `None` when indeterminate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<f64>,
    /// Bytes downloaded in the current download phase; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloaded_bytes: Option<u64>,
    /// Expected total bytes in the current phase; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<u64>,
    /// Estimated total bytes when the engine only provides an estimate;
    /// `None` when unavailable or not applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_bytes_estimate: Option<u64>,
    /// Current speed in bytes/second; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_bps: Option<u64>,
    /// Estimated seconds remaining; `None` when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eta_seconds: Option<u64>,
    /// Current stage; `None` means a regular download update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<DownloadStage>,
}

/// Payload for [`EVENT_DOWNLOAD_STATE`].
///
/// Carries the full updated job snapshot so the UI can update its store
/// incrementally by job ID without refetching the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStateEvent {
    /// Updated job snapshot.
    pub job: DownloadJob,
    /// Optional safe reason key/summary (for example an interruption reason);
    /// never raw engine output. `None` for ordinary transitions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Payload for [`EVENT_PLAYLIST_SUMMARY`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummaryEvent {
    /// Updated aggregate summary for one playlist download group.
    pub summary: PlaylistSummary,
}

/// Payload for [`EVENT_YOUTUBE_AUTH_STATE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeAuthStateEvent {
    /// Updated non-secret connection status.
    pub status: YouTubeAuthStatus,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::download::DownloadStatus;
    use crate::media::FormatPreset;

    fn sample_job() -> DownloadJob {
        DownloadJob {
            id: "job-1".into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            playlist_index: None,
            title: "Example video".into(),
            channel: None,
            duration_seconds: Some(213),
            preset: FormatPreset::Best,
            status: DownloadStatus::Running,
            progress: Some(0.25),
            downloaded_bytes: Some(1024),
            total_bytes: Some(4096),
            speed_bps: Some(256),
            eta_seconds: Some(12),
            dest_dir: None,
            file_path: None,
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00Z".into(),
            started_at: Some("2026-12-21T00:00:01Z".into()),
            finished_at: None,
        }
    }

    #[test]
    fn event_names_are_fixed() {
        assert_eq!(EVENT_DOWNLOAD_PROGRESS, "download://progress");
        assert_eq!(EVENT_DOWNLOAD_STATE, "download://state");
        assert_eq!(EVENT_PLAYLIST_SUMMARY, "playlist://summary");
        assert_eq!(EVENT_YOUTUBE_AUTH_STATE, "youtube://auth");
    }

    #[test]
    fn youtube_auth_event_roundtrips() {
        let event = YouTubeAuthStateEvent {
            status: YouTubeAuthStatus {
                connected: true,
                connected_at: Some("2026-12-22T14:00:00.000Z".into()),
                account_name: Some("Sami Creator".into()),
            },
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["status"]["connected"], true);
        assert_eq!(value["status"]["connectedAt"], "2026-12-22T14:00:00.000Z");
        assert_eq!(
            serde_json::from_value::<YouTubeAuthStateEvent>(value).unwrap(),
            event
        );
        assert!(serde_json::from_value::<YouTubeAuthStateEvent>(json!({})).is_err());
    }

    #[test]
    fn progress_event_roundtrips_and_omits_unknown_values() {
        let event = DownloadProgressEvent {
            job_id: "job-1".into(),
            progress: Some(0.5),
            downloaded_bytes: Some(1024),
            total_bytes: None,
            total_bytes_estimate: Some(2048),
            speed_bps: Some(512),
            eta_seconds: None,
            stage: Some(DownloadStage::Muxing),
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["jobId"], "job-1");
        assert_eq!(value["totalBytesEstimate"], 2048);
        assert!(value.get("totalBytes").is_none());
        assert!(value.get("etaSeconds").is_none());
        assert_eq!(value["stage"], "muxing");
        assert_eq!(
            serde_json::from_value::<DownloadProgressEvent>(value).unwrap(),
            event
        );

        let partial: DownloadProgressEvent =
            serde_json::from_value(json!({"jobId": "job-1", "extra": true})).unwrap();
        assert_eq!(partial.progress, None);
        assert_eq!(partial.downloaded_bytes, None);
        assert_eq!(partial.stage, None);
    }

    #[test]
    fn state_event_roundtrips_with_nested_job_and_optional_reason() {
        let event = DownloadStateEvent {
            job: sample_job(),
            reason: Some("interrupted_by_shutdown".into()),
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["job"]["id"], "job-1");
        assert_eq!(value["reason"], "interrupted_by_shutdown");
        assert_eq!(
            serde_json::from_value::<DownloadStateEvent>(value).unwrap(),
            event
        );

        let no_reason: DownloadStateEvent = serde_json::from_value(json!({"job": {
            "id": "job-1",
            "videoId": "dQw4w9WgXcQ",
            "createdAt": "2026-12-21T00:00:00Z"
        }}))
        .unwrap();
        assert_eq!(no_reason.reason, None);
        assert_eq!(no_reason.job.status, DownloadStatus::Queued);
    }

    #[test]
    fn playlist_summary_event_roundtrips() {
        let event = PlaylistSummaryEvent {
            summary: PlaylistSummary {
                playlist_id: "PL1".into(),
                title: Some("Playlist".into()),
                total: 2,
                queued: 0,
                running: 1,
                paused: 0,
                completed: 1,
                failed: 0,
                canceled: 0,
                skipped: 0,
                overall_progress: Some(0.5),
                updated_at: "2026-12-21T00:00:02Z".into(),
            },
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["summary"]["playlistId"], "PL1");
        assert_eq!(value["summary"]["overallProgress"], 0.5);
        assert_eq!(
            serde_json::from_value::<PlaylistSummaryEvent>(value).unwrap(),
            event
        );
    }
}
