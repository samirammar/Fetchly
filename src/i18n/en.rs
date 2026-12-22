//! English dictionary for every user-visible UI string (T-602).
//!
//! The `text` match is exhaustive over [`MessageKey`], so a key without an
//! English translation is a compile error. Parameterized copy lives in the
//! small formatting helpers at the bottom of this file.

use super::MessageKey;

pub(super) const fn text(key: MessageKey) -> &'static str {
    use MessageKey::*;
    match key {
        // Shared error catalog (T-405 stable message keys).
        ErrInvalidInput => "The request isn't valid.",
        ErrInvalidUrl => "That link isn't a supported YouTube URL.",
        ErrNotFound => "This item wasn't found.",
        ErrVideoUnavailable => "This video is unavailable.",
        ErrVideoPrivate => {
            "This video is private. Sign in with an authorized YouTube account to view or download it."
        }
        ErrVideoDeleted => "This video was deleted.",
        ErrGeoBlocked => "This video isn't available in your region.",
        ErrLiveUnsupported => "Live streams can't be downloaded in v1.",
        ErrPlaylistEmpty => "This playlist has no entries.",
        ErrPlaylistUnavailable => "This playlist isn't available.",
        ErrNetwork => "Couldn't reach YouTube.",
        ErrEngineTimeout => "The download took too long.",
        ErrCanceled => "The request was canceled.",
        ErrEngineNotInstalled => "yt-dlp isn't installed or configured.",
        ErrFfmpegNotInstalled => "FFmpeg isn't installed or configured.",
        ErrEngineNotExecutable => "The download engine couldn't be run.",
        ErrEngineProcessFailed => "The download engine stopped unexpectedly.",
        ErrEngineParseError => "The engine output couldn't be read.",
        ErrEngineIoError => "The download engine couldn't be started.",
        ErrYoutubeSignInRequired => {
            "YouTube requires sign-in to access this content. Sign in with an authorized account to view or download it."
        }
        ErrDiskFull => "There isn't enough disk space.",
        ErrPermissionDenied => "Access to the file or folder was denied.",
        ErrFileExists => "A file with that name already exists.",
        ErrPathOutsideRoot => "The destination path isn't allowed.",
        ErrDuplicateDownload => "This video is already downloading or saved.",
        ErrInvalidStateTransition => "That action isn't allowed for this job.",
        ErrDatabaseError => "The download list couldn't be updated.",
        ErrSettingsInvalid => "The settings aren't valid.",
        ErrInternal => "Something went wrong.",

        // Shared suggested actions (T-405 stable action keys).
        ActionFixInput => "Check the entered details or settings and try again.",
        ActionRefresh => "Refresh the download list and try again.",
        ActionTryAnotherVideo => {
            "Try another public video or playlist, or sign in with an authorized YouTube account to access private content you're allowed to view or download; bypassing restrictions isn't supported."
        }
        ActionWaitForCompletion => {
            "You can still watch live streams in the player. Try again after the broadcast ends."
        }
        ActionCheckConnection => "Check your internet connection and try again.",
        ActionRetry => "Try again.",
        ActionOpenSettings => {
            "Open Settings to install or configure yt-dlp or FFmpeg. For video downloads without FFmpeg, you can also choose Audio only (M4A)."
        }
        ActionTryLater => {
            "Sign in with an authorized YouTube account to access private content you're allowed to view or download, or try again later with public content. Bypassing restrictions isn't supported."
        }
        ActionFreeSpace => "Free up disk space and try again.",
        ActionCheckPermissions => "Check folder permissions and try again.",
        ActionChangeDestination => "Choose a different destination in Settings and try again.",
        ActionOpenDownloads => "Open Downloads to see its progress.",
        DownloadFailedGeneric => "The download failed.",

        // Shared / common controls.
        CommonWorking => "Working",
        CommonLoading => "Loading",
        CommonDismissMessage => "Dismiss message",
        CommonClose => "Close",
        CommonCancel => "Cancel",
        CommonRetry => "Retry",
        CommonDismiss => "Dismiss",
        CommonProgress => "Progress",
        CommonOpen => "Open",
        CommonOpenDownloads => "Open Downloads",
        CommonOpenSettings => "Open Settings",
        CommonOpenWatch => "Open Watch",
        UnitByte => "B",
        UnitKilobyte => "KB",
        UnitMegabyte => "MB",
        UnitGigabyte => "GB",
        UnitPerSecond => "s",
        UnitSeconds => "s",
        UnitMinutes => "m",
        UnitHours => "h",

        // Shell and routing.
        ShellBrandHomeAria => "Fetchly home",
        ShellPrimaryNavAria => "Primary navigation",
        ShellSidebarAccountConnectedNote => {
            "You can view and download private, membership, and public content."
        }
        ShellSidebarAccountSignedOutNote => {
            "Sign in to view and download private or membership content."
        }
        ShellSidebarAccountSignOut => "Sign out",
        ShellLoadingSettings => "Loading settings",
        ShellThemeGroupAria => "Theme",
        ShellThemeSystem => "System",
        ShellThemeLight => "Light",
        ShellThemeDark => "Dark",
        ShellLanguageGroupAria => "Language",
        LanguageNameEnglish => "English",
        LanguageNameArabic => "العربية",
        ShellSettingsUnavailable => "Saved settings unavailable",
        ShellPreferenceNotSaved => "Preference not saved",
        NavHome => "Home",
        NavWatch => "Watch",
        NavPlaylist => "Playlist",
        NavDownloads => "Downloads",
        NavLibrary => "Library",
        NavSettings => "Settings",
        NavAbout => "About",
        RouteHomeDescription => "Search YouTube or open a pasted YouTube link.",
        RouteWatchDescription => {
            "Watch a YouTube video with the official embedded player and download it at a chosen quality."
        }
        RoutePlaylistDescription => {
            "Browse playlist entries, select items, preview what will download, and start playlist downloads."
        }
        RouteDownloadsDescription => {
            "Follow active downloads, pause or resume jobs, cancel transfers, and retry failures."
        }
        RouteLibraryDescription => {
            "Browse completed downloads, search and filter by playlist, and use safe file actions."
        }
        RouteSettingsDescription => {
            "Configure downloads, default quality, concurrency, notifications, external engine paths, language, and theme."
        }
        RouteAboutDescription => {
            "App version, engine status, keyboard shortcuts, local documents, and privacy-safe diagnostics."
        }
        AboutEyebrow => "Fetchly · About",

        // Common fallbacks.
        UntitledVideo => "Untitled video",
        UnknownChannel => "Unknown channel",
        UntitledPlaylist => "Untitled playlist",
        UntitledEntry => "Untitled entry",

        // Home and search.
        HomeTitle => "Watch or search YouTube",
        HomeDescription => {
            "Paste a YouTube video or playlist link, or search YouTube to find something to watch."
        }
        HomeSearchSectionAria => "Search YouTube or open a link",
        HomeInputLabel => "YouTube link or search",
        HomeInputPlaceholder => "Paste a YouTube link or search YouTube",
        HomeInputHintEmpty => {
            "Paste a link from youtube.com or youtu.be, or type keywords to search."
        }
        HomeInputHintUrl => "Link detected. Fetchly validates it before opening Watch or Playlist.",
        HomeInputHintSearch => "Search query detected. Submit to search YouTube.",
        HomeSubmitGo => "Go",
        HomeSubmitOpen => "Open",
        HomeSubmitSearch => "Search",
        HomeSubmitChecking => "Checking...",
        HomeEmptyInputError => "Enter a YouTube link or a search phrase first.",
        HomeInvalidUrlError => {
            "That link isn't a supported YouTube URL. Paste a link from youtube.com or youtu.be."
        }
        HomeResultsSectionAria => "YouTube search and results",
        HomeIdleTitle => "Search YouTube or paste a link",
        HomeIdleDescription => {
            "Type keywords to search YouTube, or paste a video or playlist link to open it directly."
        }
        HomeCancelSearch => "Cancel search",
        HomeNoResultsTitle => "No results found",
        SearchErrorTitleInvalidInput => "That search couldn't be used.",
        SearchErrorTitleInvalidUrl => "That link isn't a supported YouTube URL.",
        SearchErrorTitleNetwork => "Couldn't reach YouTube.",
        SearchErrorTitleTimeout => "YouTube search took too long.",
        SearchErrorTitleCanceled => "The search was canceled.",
        SearchErrorTitleEngineNotInstalled => "yt-dlp isn't installed or configured.",
        SearchErrorTitleEngineNotExecutable => "The search engine couldn't be run.",
        SearchErrorTitleEngineProcessFailed => "The search stopped unexpectedly.",
        SearchErrorTitleEngineParseError => "The search results couldn't be read.",
        SearchErrorTitleEngineIoError => "The search engine couldn't be started.",
        SearchErrorTitleSignIn => "YouTube requires sign-in for this search.",
        SearchErrorTitleInternal => "Something went wrong.",
        SearchErrorTitleGeneric => "Couldn't search YouTube.",
        SearchErrorGuidanceInvalidInput => {
            "Check the search phrase (up to 200 characters) and try again."
        }
        SearchErrorGuidanceInvalidUrl => "Paste a link from youtube.com or youtu.be.",
        SearchErrorGuidanceNetwork => "Check your internet connection and try again.",
        SearchErrorGuidanceRetry => "Try again.",
        SearchErrorGuidanceEngineNotInstalled => "Install yt-dlp or set its path in Settings.",
        SearchErrorGuidanceEngineNotExecutable => "Check the engine path in Settings.",
        SearchErrorGuidanceSignIn => {
            "Signing in enables authorized private content access; try another search."
        }
        SearchResultsAria => "Search results",
        SearchResultWatch => "Watch",
        HomeQuickLinksAria => "Quick links",
        HomeQuickLinksTitle => "Quick links",
        HomeQuickDownloadsDesc => "Check the download queue, progress, and job actions.",
        HomeQuickLibraryDesc => "Browse completed downloads and play them locally.",

        // Watch and video info.
        WatchEmptyInputError => "Enter a YouTube video or playlist link first.",
        WatchDurationNotAvailable => "Not available",
        WatchStatusAvailable => "Available",
        WatchStatusLiveNow => "Live now",
        WatchStatusScheduled => "Scheduled",
        WatchStatusUnavailable => "Unavailable",
        WatchNoticeLive => {
            "This stream is live. You can watch it here, but live streams can't be downloaded in v1."
        }
        WatchNoticeScheduled => {
            "This premiere or live event hasn't started yet. Check back when it's available."
        }
        WatchNoticeUnavailable => {
            "This video is private, deleted, or otherwise unavailable. If it's private content shared with you, sign in with an authorized YouTube account to view or download it."
        }
        WatchDownloadDisabledNoFormats => "No downloadable formats were reported for this video.",
        WatchDownloadDisabledNotWired => "Downloading isn't available for this video right now.",
        WatchNoQualitiesReported => "No video qualities reported",
        WatchAudioOnlyAvailable => "Audio-only M4A available",
        WatchAudioOnlyUnavailable => "Audio-only M4A unavailable",
        WatchMuxingNote => "Some video qualities mux separate video and audio streams with FFmpeg.",
        WatchInvalidVideoLinkError => "That link doesn't point to a valid YouTube video.",
        WatchInvalidPlaylistLinkError => "That link doesn't point to a valid YouTube playlist.",
        WatchLoadingInfo => "Loading video information",
        WatchDurationLabel => "Duration",
        WatchQualitiesLabel => "Video qualities",
        WatchAudioLabel => "Audio",
        WatchOpenOnYouTube => "Open on YouTube",
        WatchCouldntOpenYouTube => "Couldn't open YouTube",
        WatchEmptySectionAria => "No video selected",
        WatchEmptyTitle => "Open a YouTube video",
        WatchEmptyDescription => {
            "Paste a YouTube link above to start watching. The official embedded player and video details will appear here."
        }
        WatchPlayerSectionAria => "Video player",
        WatchInfoSectionAria => "Video information",
        WatchActionsSectionAria => "Video actions",
        WatchPageTitle => "Watch a video",
        WatchPageDescription => {
            "Paste a YouTube link to watch a video and download it at a chosen quality."
        }
        WatchUrlSectionAria => "Open a YouTube link",
        WatchUrlLabel => "YouTube video or playlist link",
        WatchUrlHint => {
            "Paste a link from youtube.com or youtu.be. Playlist links keep their list context."
        }
        WatchDownloadUnavailableUntilLoaded => {
            "Download is unavailable until the video information loads."
        }
        WatchDownloadLabel => "Download",

        // Quality picker (T-304/T-307/T-403).
        QualityLabelBest => "Best available",
        QualityLabel1080 => "1080p",
        QualityLabel720 => "720p",
        QualityLabel480 => "480p",
        QualityLabel360 => "360p",
        QualityLabelAudio => "Audio only (M4A)",
        PresetBest => "Best available",
        PresetUpTo1080 => "Up to 1080p",
        PresetUpTo720 => "Up to 720p",
        PresetUpTo480 => "Up to 480p",
        PresetUpTo360 => "Up to 360p",
        PresetAudioOnly => "Audio only (M4A)",
        QualityHeightCapNote => {
            "Video qualities mean \"up to this height\": if that resolution isn't offered, the closest lower one is used."
        }
        QualityAudioOnlyNote => "Audio-only M4A doesn't need FFmpeg.",
        QualityFfmpegNote => {
            "Video downloads use FFmpeg to merge video and audio. Audio only (M4A) doesn't need FFmpeg."
        }
        QualityMuxingNote => {
            "This video offers separate video and audio streams that are merged with FFmpeg."
        }
        PlaylistQualityNote => {
            "Quality applies to every entry that will be downloaded. Skipped entries aren't downloaded."
        }
        QualityDetailAudio => "Audio only, saved as M4A. No FFmpeg needed.",
        QualityDetailBest => "Best available video quality",
        QualityUnavailableLive => "Live streams can't be downloaded in v1.",
        QualityUnavailableScheduled => {
            "Scheduled premieres can't be downloaded until they become available."
        }
        QualityUnavailableVideo => "This video is unavailable and can't be downloaded.",
        QualityUnavailableNoFormats => "This video has no downloadable video formats.",
        QualityUnavailableHeightCap => {
            "This video has no quality at or below the selected height limit."
        }
        QualityUnavailableAudioOnly => "This video has no audio-only M4A stream.",

        // Playlist page and panel.
        PlaylistPlaceholder => "Open a YouTube playlist to see its entries here.",
        PlaylistLoading => "Loading playlist",
        PlaylistNoPlayableHint => "No playable entries can be downloaded from this playlist.",
        PlaylistNoSelectionError => "Select at least one available entry to download.",
        PlaylistNoSelectionHint => {
            "Select at least one available entry to enable Download selected, or use Download all."
        }
        PlaylistDownloadSelected => "Download selected",
        PlaylistDownloadAll => "Download all",
        PlaylistSelectionGroupAria => "Playlist selection",
        PlaylistSelectAll => "Select all",
        PlaylistSelectAllUnavailable => "Select all unavailable: no playable entries",
        PlaylistClearAll => "Clear all",
        PlaylistClearAllUnavailable => "Clear all unavailable: no entries selected",
        PlaylistNowPlaying => "Now playing",
        PlaylistPageTitle => "YouTube playlist",
        PlaylistPageDescription => {
            "Browse playlist entries, select videos to download, preview what will download or be skipped, and jump to any available item. The first available entry starts automatically."
        }
        PlaylistEmptySectionAria => "No playlist selected",
        PlaylistEmptyTitle => "Open a YouTube playlist",
        PlaylistEmptyDescription => {
            "Paste a playlist link on the Watch page to see its entries here."
        }
        PlaylistUnavailableDeleted => "Deleted video",
        PlaylistUnavailablePrivate => "Private video",
        PlaylistUnavailableMissingId => "Missing video ID",
        PlaylistUnavailableGeneric => "Unavailable video",

        // Downloads formatting and page.
        DownloadStatusQueued => "Queued",
        DownloadStatusDownloading => "Downloading",
        DownloadStatusCompleted => "Completed",
        DownloadStatusFailed => "Failed",
        DownloadStatusPaused => "Paused",
        DownloadStatusCanceled => "Canceled",
        DownloadStageMuxing => "Muxing",
        DownloadStageProcessing => "Processing",
        DownloadUntitled => "Untitled download",
        DownloadNoteQueued => "Waiting in queue.",
        DownloadNotePaused => "Paused. Resume to continue.",
        DownloadNoteCanceled => "Canceled. Partial files were removed.",
        DownloadNoteCompleted => "Completed and saved to your library.",
        DownloadRetryLimitReached => {
            "Retry limit reached. Start a new download from the video page."
        }
        DownloadStatsTransferred => "Transferred",
        DownloadStatsSpeed => "Speed",
        DownloadStatsEta => "ETA",
        DownloadActionPause => "Pause",
        DownloadActionResume => "Resume",
        DownloadActionRetryFailed => "Retry failed",
        DownloadFilterAll => "All",
        DownloadFilterActive => "Active",
        DownloadFilterCompleted => "Completed",
        DownloadFilterFailed => "Failed",
        DownloadsEmptyAllTitle => "No downloads yet",
        DownloadsEmptyAllDescription => {
            "Start a download from a video on the Watch page. Active, completed, and failed jobs appear here."
        }
        DownloadsEmptyActiveTitle => "No active downloads",
        DownloadsEmptyActiveDescription => "Queued, downloading, and paused jobs appear here.",
        DownloadsEmptyCompletedTitle => "No completed downloads",
        DownloadsEmptyCompletedDescription => {
            "Completed downloads appear here once a download finishes."
        }
        DownloadsEmptyFailedTitle => "No failed downloads",
        DownloadsEmptyFailedDescription => "Failed and canceled downloads appear here.",
        DownloadsPageTitle => "Download queue",
        DownloadsActionFailed => "Download action failed",
        DownloadsLoadingAria => "Loading downloads",
        DownloadsEmptySectionAria => "No downloads",
        DownloadsTabsAria => "Download filters",
        DownloadsShowAll => "Show all downloads",
        CancelDialogTitle => "Cancel download?",
        CancelDialogDescription => {
            "This stops the download and removes its partial files. Completed files aren't affected."
        }
        CancelDialogKeep => "Keep downloading",
        CancelDialogConfirm => "Cancel download",
        GroupCancelDialogTitle => "Cancel playlist download?",
        GroupCancelDialogDescription => {
            "This stops every queued, downloading, and paused entry in this playlist and removes their partial files. Completed and failed entries aren't affected."
        }
        GroupCancelConfirm => "Cancel playlist download",
        GroupPlaylistProgress => "Playlist progress",
        GroupCountersAria => "Playlist download counters",
        GroupCounterRunning => "Running",
        GroupCounterQueued => "Queued",
        GroupCounterPaused => "Paused",
        GroupCounterCompleted => "Completed",
        GroupCounterFailed => "Failed",
        GroupCounterCanceled => "Canceled",
        GroupCounterSkipped => "Skipped",
        GroupSummaryLoading => "Loading playlist summary...",
        GroupRetrySummary => "Retry summary",
        GroupRetryLimitNote => {
            "Some failed entries reached the retry limit. Start a new download from the playlist page to try them again."
        }
        GroupEmptyEntries => {
            "No individual entries exist for this group. Skipped entries were not queued."
        }
        GroupEntryProgress => "Entry progress",
        GroupNotePaused => "Paused. Resume from the group or entry.",
        GroupNoteCompleted => "Completed.",
        GroupEntryRetryLimit => "Retry limit reached for this entry.",

        // Library.
        LibraryPageTitle => "Your library",
        LibraryPageDescription => {
            "Browse completed downloads, play them locally, open their folder, or delete downloaded files safely."
        }
        LibraryDeleteModalTitle => "Remove from library?",
        LibraryActionErrorTitle => "Library action failed",
        LibraryRefreshErrorTitle => "Library refresh failed",
        LibraryDismissNoticeAria => "Dismiss notice",
        LibraryLoadingAria => "Loading library",
        LibraryControlsAria => "Library search and filters",
        LibrarySearchFilterAria => "Search and filter library",
        LibrarySearchLabel => "Search",
        LibrarySearchPlaceholder => "Search by title or channel",
        LibraryClearSearchAria => "Clear search",
        LibraryAllPlaylists => "All playlists",
        LibraryClearFilters => "Clear filters",
        LibraryRefreshAria => "Refresh library",
        LibraryRefreshLabel => "Refresh",
        LibraryRefreshing => "Refreshing library…",
        LibraryLiveUnavailable => {
            "Live updates are unavailable. Use Refresh to update the library after a download completes."
        }
        LibraryLocalPlayerAria => "Local player",
        LibraryEmptyTitle => "Your library is empty",
        LibraryEmptyDescription => {
            "Completed downloads appear here automatically. Start a download from a video on the Watch page."
        }
        LibraryNoMatchesTitle => "No matching items",
        LibraryNoMatchesDescription => "No library items match your search or playlist filter.",
        LibraryItemsAria => "Library items",
        LibrarySizeLabel => "Size",
        LibraryDownloadedLabel => "Downloaded",
        LibraryMissingNote => {
            "The file for this item is missing on disk. Play and Open folder are disabled; you can still remove the library record."
        }
        LibraryOpenFolder => "Open folder",
        LibraryPlay => "Play",
        LibraryDelete => "Delete",
        LibraryRemove => "Remove",
        LibraryStatusAvailable => "Available",
        LibraryStatusMissing => "Missing",
        LibraryDeleteMissingTitle => "Remove missing item?",
        LibraryDeleteTitle => "Delete downloaded file?",
        LibraryDeleteMissingDescription => {
            "The file for this item is already missing from disk. This only removes the library record; nothing else on disk is touched."
        }
        LibraryDeleteDescription => {
            "This permanently deletes the file from disk and removes it from your library. This can't be undone."
        }
        LibraryDeleteMissingConfirm => "Remove record",
        LibraryDeleteConfirm => "Delete permanently",
        LibraryDeleteTargetLabel => "Item",
        LibraryDeleteWorking => "Working…",
        MonthJan => "Jan",
        MonthFeb => "Feb",
        MonthMar => "Mar",
        MonthApr => "Apr",
        MonthMay => "May",
        MonthJun => "Jun",
        MonthJul => "Jul",
        MonthAug => "Aug",
        MonthSep => "Sep",
        MonthOct => "Oct",
        MonthNov => "Nov",
        MonthDec => "Dec",

        // Local player (T-504).
        LocalPlayerBack => "Back to library",
        LocalPlayerEyebrow => "Local player",
        LocalPlayerLoadingItem => "Loading item…",
        LocalPlayerClose => "Close player",
        LocalPlayerLoadingAria => "Loading player",
        LocalPlayerLoadingDetails => "Loading item details…",
        LocalPlayerMissingFileTitle => "File missing",
        LocalPlayerMissingFileMessage => {
            "The file for this item is missing on disk, so it can't be played. Return to the library to choose another item or remove this record."
        }
        LocalPlayerNotFoundTitle => "Item not found",
        LocalPlayerNotFoundMessage => {
            "This item is no longer in your library. Return to the library and choose another item."
        }
        LocalPlayerInvalidIdTitle => "Can't play this item",
        LocalPlayerInvalidIdMessage => {
            "This library item can't be played because its identifier isn't valid. Return to the library and choose another item."
        }
        LocalPlayerMediaErrorTitle => "Can't play this file",
        LocalPlayerMediaErrorMessage => {
            "The video couldn't be played. The file may be missing, damaged, or in a format this app can't play. Try again or return to the library."
        }
        LocalPlayerLibraryErrorTitle => "Couldn't load item",
        LocalPlayerLibraryErrorMessage => {
            "The library details for this item couldn't be loaded. Try again or return to the library."
        }
        LocalPlayerMediaErrorInterrupted => "Playback was interrupted before the file could load.",
        LocalPlayerMediaErrorRead => "The file couldn't be read from local storage.",
        LocalPlayerMediaErrorDamaged => {
            "The file is damaged or uses a format this app can't decode."
        }
        LocalPlayerMediaErrorUnsupported => {
            "This file format isn't supported by the built-in player."
        }
        LocalPlayerMediaErrorGeneric => "The file couldn't be played.",
        LocalPlayerItemDetailsAria => "Item details",
        LocalPlayerLoadingVideo => "Loading video",
        LocalPlayerLoadingVideoText => "Loading video…",
        LocalPlayerControlsAria => "Playback controls",
        LocalPlayerMute => "Mute",
        LocalPlayerUnmute => "Unmute",
        LocalPlayerSeek => "Seek",
        LocalPlayerPlaybackTimeAria => "Playback time",
        LocalPlayerVolume => "Volume",
        LocalPlayerFullscreen => "Fullscreen",
        LocalPlayerExitFullscreen => "Exit fullscreen",
        LocalPlayerPlayRejected => "Playback couldn't start. Press Play again.",
        LocalPlayerBuffering => "Buffering…",

        // Settings.
        SettingsErrorConcurrency => "Concurrency must be a whole number between 1 and 3.",
        SettingsErrorPathControl => "Path must not contain control characters.",
        SettingsErrorPathWhitespace => "Path must not have leading or trailing whitespace.",
        SettingsErrorPathAbsolute => "Path must be an absolute path.",
        SettingsErrorPathRoot => "Path must not be the filesystem root.",
        SettingsEngineWarningInvalidCustomPath => {
            "The custom path is invalid. Enter an absolute path to the executable file or clear it to use PATH discovery."
        }
        SettingsEngineWarningVersionProbeFailed => {
            "The engine was found, but its version couldn't be checked. Verify it is a working executable or choose another path."
        }
        SettingsEngineWarningVersionUnrecognized => {
            "The engine was found, but it didn't report a recognized version. Verify it is a working executable or choose another path."
        }
        SettingsEngineWarningYtDlpVersionOld => {
            "This yt-dlp version is old. Update yt-dlp for the best compatibility."
        }
        SettingsEngineWarningUnknown => {
            "The engine reported a warning. Verify the configured path."
        }
        SettingsEngineSetupGuidance => {
            "Fetchly never installs, updates, or runs setup commands for external engines. Install yt-dlp and FFmpeg with your system package manager or from their official releases, then choose their executable paths here or make them available on PATH."
        }
        SettingsEngineStatusSavedPathsNote => {
            "Engine status checks the saved paths. Save changes before refreshing engines after editing a path."
        }
        SettingsYtDlpAvailableGuidance => {
            "yt-dlp is ready for video metadata, search, and downloads."
        }
        SettingsYtDlpMissingGuidance => {
            "yt-dlp isn't installed or configured. Install yt-dlp and make sure it is available on PATH, or choose its executable path above."
        }
        SettingsYtDlpNotExecutableGuidance => {
            "The yt-dlp path couldn't be run. Choose an executable file for yt-dlp or clear the path to search PATH."
        }
        SettingsFfmpegAvailableGuidance => {
            "FFmpeg is ready to merge video and audio for video downloads."
        }
        SettingsFfmpegMissingGuidance => {
            "FFmpeg isn't installed or configured. Install it for video downloads, or choose its executable path above. Audio-only (M4A) downloads work without FFmpeg."
        }
        SettingsFfmpegNotExecutableGuidance => {
            "The FFmpeg path couldn't be run. Choose an executable file for FFmpeg or clear the path to search PATH."
        }
        SettingsEngineStateAvailable => "Available",
        SettingsEngineStateMissing => "Not found",
        SettingsEngineStateNotExecutable => "Not executable",
        SettingsDefaultDownloadDirLabel => "Default (Downloads/Fetchly)",
        SettingsAutoDetectEngineLabel => "Auto-detect on PATH",
        SettingsQualityNoteBest => "Picks the best available quality automatically.",
        SettingsQualityNote1080 => "Up to 1080p; falls back to the closest lower quality.",
        SettingsQualityNote720 => "Up to 720p; falls back to the closest lower quality.",
        SettingsQualityNote480 => "Up to 480p; falls back to the closest lower quality.",
        SettingsQualityNote360 => "Up to 360p; falls back to the closest lower quality.",
        SettingsQualityNoteAudio => "Audio-only M4A. No FFmpeg needed.",
        SettingsLoadErrorTitle => "Couldn't load settings",
        SettingsSaveErrorTitle => "Couldn't save settings",
        SettingsPickerErrorTitle => "Couldn't open the picker",
        SettingsEngineStatusErrorTitle => "Engine status unavailable",
        SettingsEngineRefreshErrorTitle => "Couldn't refresh engine status",
        SettingsSavedNotice => {
            "Settings saved. Changes take effect immediately; concurrency applies to downloads started from now on."
        }
        SettingsSavedEngineNotice => {
            "Settings saved. Engine status is refreshing for the saved paths; concurrency applies to downloads started from now on."
        }
        SettingsThemeNoteSystem => "Follows your system light or dark appearance.",
        SettingsThemeNoteLight => "Always use the light appearance.",
        SettingsThemeNoteDark => "Always use the dark appearance.",
        SettingsPageDescription => {
            "Configure your YouTube account sign-in, downloads, external engines, language, and appearance. Changes apply immediately after saving."
        }
        SettingsGeneralTitle => "General",
        SettingsGeneralDescription => {
            "Language and appearance apply immediately after saving, without restarting the app."
        }
        SettingsAppearanceLanguageLegend => "Appearance & Language",
        SettingsLanguageLabel => "Language",
        SettingsLanguageEnglishNote => "Left-to-right interface.",
        SettingsLanguageArabicNote => "Right-to-left interface.",
        SettingsLanguageHint => {
            "The interface language and text direction update immediately after saving."
        }
        SettingsThemeLabel => "Theme",
        SettingsThemeHint => "Theme changes apply immediately after saving.",
        SettingsDownloadsSectionDescription => {
            "Choose where files are saved, the default quality, how many downloads run at once, and notifications."
        }
        SettingsDownloadPreferencesLegend => "Download preferences",
        SettingsDownloadFolderLabel => "Download folder",
        SettingsDownloadFolderPlaceholder => "Default downloads folder (Fetchly)",
        SettingsChooseFolder => "Choose folder…",
        SettingsResetDefault => "Reset to default",
        SettingsDownloadFolderHint => {
            "Leave empty to use the default Fetchly folder in your Downloads. Changing the download folder does not move existing files; the library keeps existing paths."
        }
        SettingsSavedPrefix => "Saved: ",
        SettingsDefaultQualityLabel => "Default quality",
        SettingsDefaultQualityHint => {
            "Preselected in the download dialog; you can still change it before each download. Video qualities mean up to the chosen height. Audio-only M4A does not need FFmpeg."
        }
        SettingsConcurrencyLabel => "Simultaneous downloads",
        SettingsConcurrencyHint => {
            "How many downloads can run at the same time (1–3). Takes effect for downloads started after saving."
        }
        SettingsNotificationsLabel => "Download notifications",
        SettingsNotificationsHint => {
            "Show a desktop notification when a download finishes or fails."
        }
        SettingsEnginesTitle => "Engines",
        SettingsEnginesDescription => {
            "External tools used for downloading: yt-dlp and FFmpeg. Paths are optional; leave them empty to detect on PATH."
        }
        SettingsEnginePathsLegend => "Engine paths",
        SettingsYtDlpPathLabel => "yt-dlp executable path (optional)",
        SettingsYtDlpPlaceholder => "Auto-detect yt-dlp on PATH",
        SettingsChooseFile => "Choose file…",
        SettingsClear => "Clear",
        SettingsYtDlpHint => {
            "Leave empty to search PATH. Enter an absolute path to a specific yt-dlp executable."
        }
        SettingsFfmpegPathLabel => "FFmpeg executable path (optional)",
        SettingsFfmpegPlaceholder => "Auto-detect FFmpeg on PATH",
        SettingsFfmpegHint => {
            "Leave empty to search PATH. FFmpeg is required for video downloads; audio-only (M4A) does not need it."
        }
        SettingsEngineStatusTitle => "Engine status",
        SettingsRefreshEngines => "Refresh engines",
        SettingsEngineVersionPrefix => "Version ",
        SettingsRefreshingEngineStatus => "Refreshing engine status…",
        SettingsCheckingEngineStatus => "Checking engine status",
        SettingsEngineUnavailable => {
            "Engine status is unavailable right now. Use Refresh engines to try again."
        }
        SettingsUnsavedChanges => "You have unsaved changes.",
        SettingsDiscardChanges => "Discard changes",
        SettingsSaveChanges => "Save changes",

        // YouTube account sign-in (T-806).
        SettingsYouTubeAccountTitle => "YouTube account",
        SettingsYouTubeAccountDescription => {
            "Optional official Google/YouTube sign-in for viewing and downloading private or unlisted content you're authorized to access."
        }
        SettingsYouTubeAccountConnected => "Connected",
        SettingsYouTubeAccountDisconnected => "Not connected",
        SettingsYouTubeAccountLoading => "Checking YouTube account...",
        SettingsYouTubeAccountConnectedNote => {
            "You can view and download private content shared with this account using the normal player and download flow."
        }
        SettingsYouTubeAccountDisconnectedNote => {
            "Sign in with your own Google/YouTube account to view and download private content you own or were invited to view. Fetchly never sees your password or imports external browser cookies."
        }
        SettingsYouTubeAccountSignIn => "Sign in with YouTube",
        SettingsYouTubeAccountDisconnect => "Disconnect account",
        SettingsYouTubeAccountOpened => {
            "Complete sign-in in the YouTube window, then return to Fetchly."
        }
        SettingsYouTubeAccountNotCompleted => "Sign-in wasn't completed. You can try again.",
        SettingsYouTubeAccountConnectedNotice => {
            "YouTube account connected. Authorized private content can be viewed and downloaded like public content."
        }
        SettingsYouTubeAccountDisconnectedNotice => {
            "YouTube account disconnected and local browsing data cleared."
        }
        SettingsYouTubeAccountActionErrorTitle => "YouTube account action failed",
        SettingsYouTubeAccountPrivacyNote => {
            "Session data stays in this app's local WebView storage with restricted permissions. The account card shows the display name YouTube returns for the signed-in account; only that name, the connection status, and the connection time are stored locally in SQLite. For authorized downloads, Fetchly hands only this app's own YouTube session to its local yt-dlp process through a temporary private cookie file deleted after each job; it never imports external browser cookies, never stores or logs email addresses, cookies, or tokens, and never sends them anywhere else."
        }
        WatchPrivateSignInHint => {
            "This video appears to be private. If your account owns it or was invited to view it, sign in with YouTube to watch or download it."
        }
        WatchPrivateAccessNote => {
            "Private and authenticated content can be viewed and downloaded when your signed-in YouTube account is authorized to access it."
        }
        WatchPrivateSignInAction => "Sign in to view or download private video",
        WatchPrivateSignInConnected => {
            "YouTube account connected. If the video still doesn't load, open it on YouTube. Authorized private content can be viewed or downloaded like public content."
        }
        WatchPrivateSignInPending => {
            "Finish signing in in the YouTube window, then return to Fetchly."
        }
        WatchPrivateAccountErrorTitle => "YouTube sign-in failed",

        // YouTube player.
        PlayerStateUnstarted => "Unstarted",
        PlayerStateEnded => "Ended",
        PlayerStatePlaying => "Playing",
        PlayerStatePaused => "Paused",
        PlayerStateBuffering => "Buffering",
        PlayerStateVideoCued => "Video cued",
        PlayerStateUnknown => "Unknown",
        PlayerConnectionIdle => "Idle",
        PlayerConnectionLoadingEmbed => "Loading embed",
        PlayerConnectionListening => "Connecting",
        PlayerConnectionConnected => "Connected",
        PlayerConnectionTimedOut => "Player did not respond",
        PlayerErrorInvalidVideoIdTitle => "This is not a valid YouTube video ID.",
        PlayerErrorInvalidVideoIdGuidance => {
            "Use an 11-character YouTube video ID (letters, digits, - or _)."
        }
        PlayerErrorInvalidRequestTitle => "YouTube rejected the player request as invalid.",
        PlayerErrorInvalidRequestGuidance => "Reload the player or try another public video.",
        PlayerErrorHtml5PlayerTitle => {
            "YouTube's HTML5 player could not play this video in the app webview."
        }
        PlayerErrorHtml5PlayerGuidance => {
            "Reload the player, check webview media support, or try another video."
        }
        PlayerErrorVideoNotFoundTitle => {
            "This video is unavailable because it was removed, made private, or deleted."
        }
        PlayerErrorVideoNotFoundGuidance => "Try another public video.",
        PlayerErrorEmbeddingDisabledTitle => {
            "This video cannot be played in an embedded player because embedding is disabled by the owner or the video is unavailable."
        }
        PlayerErrorEmbeddingDisabledGuidance => {
            "Fetchly never bypasses embedding restrictions. Open the video on YouTube instead."
        }
        PlayerErrorOriginConfigurationTitle => {
            "YouTube rejected the embed because the app origin is not an acceptable HTTP(S) web origin (error 153)."
        }
        PlayerErrorOriginConfigurationGuidance => {
            "Playback works in development (http://localhost:1420). Packaged Linux builds need the loopback origin strategy; no origin bypass is attempted."
        }
        PlayerErrorConnectionTimeoutTitle => "The YouTube player did not respond.",
        PlayerErrorConnectionTimeoutGuidance => {
            "Check your internet connection, then reload the player or try another video."
        }
        PlayerErrorBridgeUnavailableTitle => "The YouTube player could not start in this webview.",
        PlayerErrorBridgeUnavailableGuidance => "Reload the page or restart Fetchly.",
        PlayerErrorUnknownTitle => "YouTube reported an unknown player error.",
        PlayerErrorUnknownGuidance => "Reload the player or try another public video.",
        PlayerSectionAria => "YouTube player",
        PlayerControlsAria => "Playback controls",
        PlayerVolumeLevelAria => "Volume level",

        // Single-video download dialog.
        DownloadDialogTitle => "Download video",
        DownloadDialogDescription => {
            "Choose a quality and review the destination before starting the download."
        }
        ExistingFilesNote => {
            "Existing files are never overwritten. If a file with this name already exists, Fetchly adds a number like (2)."
        }
        ExistingDownloadsLookupErrorNote => {
            "Couldn't check for existing downloads. You can still start a download; Fetchly checks duplicates before starting."
        }
        SettingsFallbackNote => {
            "Saved settings couldn't be loaded, so default options are used for this download."
        }
        DownloadStartedTitle => "Download started",
        QualityHeading => "Quality",
        DownloadDialogNotReady => "Video information isn't ready yet.",
        DownloadDialogVideoEyebrow => "Video",
        DownloadDialogDestinationHeading => "Destination",
        DownloadDialogFolderLabel => "Folder",
        DownloadDialogFileNameLabel => "File name",
        DownloadDialogUnavailable => "Unavailable",
        DownloadDialogCheckingExisting => "Checking for existing downloads...",
        DownloadDialogBlockedNote => {
            "Starting another download is unavailable until this job finishes, fails, or is canceled."
        }
        DuplicateActiveRunning => {
            "This video is already downloading. Fetchly won't start a second copy."
        }
        DuplicateActiveQueued => {
            "This video is already queued for download. Fetchly won't start a second copy."
        }
        DuplicateActivePaused => {
            "This video has a paused download. Resume or cancel it in Downloads before starting another."
        }
        DuplicateActiveGeneric => {
            "This video already has an active download. Fetchly won't start a second copy."
        }
        DuplicateCompleted => {
            "This video is already in your downloads. Starting it again is blocked if the existing file is still there."
        }
        DownloadStartQueuedMessage => {
            "Download queued. This video was added to your Downloads queue."
        }
        DownloadStartRunningMessage => "Download started. Follow its progress in Downloads.",
        DownloadStartCompletedMessage => "Download completed.",
        DownloadStartPausedMessage => "Download added and paused. Resume it in Downloads.",
        DownloadStartFailedMessage => {
            "The download was added but failed. Check Downloads for details."
        }
        DownloadStartCanceledMessage => "The download was added and canceled.",

        // Playlist start dialog.
        PlaylistStartDialogTitle => "Download playlist",
        PlaylistStartDialogDescription => {
            "Choose a quality and review what will be downloaded before starting."
        }
        PlaylistPreviewLoading => "Checking what will be downloaded...",
        PlaylistAllSkippedNote => {
            "Nothing will be downloaded: every selected entry will be skipped."
        }
        PlaylistStartedTitle => "Playlist download started",
        SkipUnavailable => "Unavailable",
        SkipLiveStream => "Live stream",
        SkipMissingVideoId => "Missing video ID",
        SkipDuplicateInPlaylist => "Duplicate in playlist",
        SkipAlreadyInLibrary => "Already in library",
        SkipActiveDownload => "Already downloading",
        SkipCompletedDownload => "Already downloaded",
        SkipUnavailableDeleted => "Deleted video in the playlist.",
        SkipUnavailablePrivate => "Private video in the playlist.",
        SkipUnavailableMissingId => "Entry has no video ID.",
        SkipUnavailableGeneric => "Unavailable video in the playlist.",
        SkipNoValidVideoId => "Entry has no valid video ID.",
        SkipDuplicateGeneric => "Duplicate of an earlier entry.",
        SkipAlreadySavedLibrary => "Already saved in your library.",
        SkipActiveDownloadDetail => "Already has an active download.",
        SkipCompletedDetail => "Already downloaded and saved.",
        PlaylistScopeAll => "All entries in this playlist",
        PlaylistDialogNotReady => "Playlist information isn't ready yet.",
        PlaylistPreviewHeading => "Download preview",
        PlaylistPreviewRetry => "Retry preview",
        PlaylistPreviewFolderFallback => "Playlist folder",
        PlaylistPreviewWillDownload => "Will download",
        PlaylistPreviewWillSkip => "Will skip",
        PlaylistPreviewSelected => "Selected",
        PlaylistPreviewSkippedReasons => "Skipped reasons",
        PlaylistPreviewSkippedEntries => "Skipped entries",
        PlaylistPreviewPlaylistFolder => "Playlist folder",

        // Download notifications (T-604).
        NotificationRegionAria => "Download notifications",
        NotificationStartedTitle => "Download started",
        NotificationCompletedTitle => "Download completed",
        NotificationFailedTitle => "Download failed",
        NotificationPlaylistStartedTitle => "Playlist download started",
        NotificationPlaylistCompletedTitle => "Playlist download completed",
        NotificationPlaylistPartialTitle => "Playlist download finished with issues",
        NotificationPlaylistFailedTitle => "Playlist download failed",
        NotificationOpenLibrary => "Open Library",
        NotificationSystemDownloadCompletedTitle => "Download complete",
        NotificationSystemDownloadFailedTitle => "Download failed",
        NotificationSystemPlaylistCompletedTitle => "Playlist complete",
        NotificationSystemPlaylistPartialTitle => "Playlist finished with issues",
        NotificationSystemPlaylistFailedTitle => "Playlist failed",

        // About & diagnostics (T-605).
        AboutAppSectionTitle => "Application",
        AboutAppDescription => {
            "A lightweight, local-first YouTube player and downloader. Playback uses the official embedded player, downloads use external yt-dlp and FFmpeg, and no account or telemetry is involved."
        }
        AboutAppVersionLabel => "Version",
        AboutAppIdentifierLabel => "Application ID",
        AboutLicenseLabel => "License",
        AboutLicenseValue => "MIT License",
        AboutEnginesSectionTitle => "Download engines",
        AboutEnginesSectionDescription => {
            "External tools discovered from Settings or PATH. Fetchly never bundles or installs them automatically."
        }
        AboutSystemSectionTitle => "System",
        AboutSystemOsLabel => "Operating system",
        AboutSystemOsVersionLabel => "OS version",
        AboutSystemArchitectureLabel => "Architecture",
        AboutSystemWebViewLabel => "WebView",
        AboutSystemUnknown => "Not reported",
        AboutDiagnosticsSectionTitle => "Diagnostics",
        AboutDiagnosticsSectionDescription => {
            "Copy a privacy-safe report for troubleshooting. It contains app, engine, OS, and WebView details only — never paths, usernames, titles, searches, cookies, tokens, or log contents."
        }
        AboutDiagnosticsLoading => "Loading diagnostics…",
        AboutDiagnosticsLoadErrorTitle => "Couldn't load diagnostics",
        AboutCopyDiagnostics => "Copy diagnostics",
        AboutDiagnosticsCopied => "Diagnostics copied to clipboard.",
        AboutDiagnosticsCopyFailed => {
            "Couldn't copy automatically. Select the report text below and copy it manually."
        }
        AboutOpenLogsFolder => "Open logs folder",
        AboutLogsFolderOpened => "Opened the logs folder.",
        AboutLogsFolderFailedTitle => "Couldn't open the logs folder",
        AboutDiagnosticsReportLabel => "Diagnostics report",
        AboutDiagnosticsReportHint => "Sanitized plain text; selectable for manual copying.",
        AboutDiagnosticsPrivacyNote => {
            "Nothing is uploaded or sent automatically. Diagnostics stay on this device unless you copy and share them yourself."
        }
        AboutShortcutsSectionTitle => "Keyboard shortcuts",
        AboutShortcutsSectionDescription => {
            "Player shortcuts for the Watch and Library players. Shortcuts are ignored while typing in a field or when Ctrl, Alt, or Meta is held."
        }
        AboutShortcutScopeLabel => "Applies to",
        AboutShortcutScopeWatch => "Watch player",
        AboutShortcutScopeLibrary => "Library player",
        AboutShortcutScopeBoth => "Watch and Library",
        AboutShortcutKeySpace => "Space",
        AboutShortcutKeyArrowLeft => "Left arrow",
        AboutShortcutKeyArrowRight => "Right arrow",
        AboutShortcutKeyM => "M",
        AboutShortcutPlayPauseTitle => "Play / Pause",
        AboutShortcutPlayPauseDescription => "Toggle playback when the player is ready.",
        AboutShortcutSeekBackTitle => "Seek backward 5 seconds",
        AboutShortcutSeekBackDescription => "Move the playhead back 5 seconds.",
        AboutShortcutSeekForwardTitle => "Seek forward 5 seconds",
        AboutShortcutSeekForwardDescription => "Move the playhead forward 5 seconds.",
        AboutShortcutMuteTitle => "Mute / Unmute",
        AboutShortcutMuteDescription => "Toggle audio mute.",
        AboutDocsSectionTitle => "Documentation",
        AboutDocsSectionDescription => {
            "Local documents open in your default viewer. Nothing is fetched from the internet, and missing documents are skipped safely."
        }
        AboutDocUserGuide => "User guide",
        AboutDocUserGuideDescription => "Search, playback, downloads, library, and settings.",
        AboutDocUsagePolicy => "Usage policy",
        AboutDocUsagePolicyDescription => {
            "Public and authorized content; no DRM or access-control bypass."
        }
        AboutDocThirdPartyLicenses => "Third-party licenses",
        AboutDocThirdPartyLicensesDescription => "Bundled libraries and external engine notes.",
        AboutDocEngineSetup => "Engine setup",
        AboutDocEngineSetupDescription => "Installing and configuring yt-dlp and FFmpeg.",
        AboutDocKeyboardShortcuts => "Keyboard shortcuts",
        AboutDocKeyboardShortcutsDescription => "Player shortcut reference.",
        AboutDocOpening => "Opening…",
        AboutDocOpened => "Opened in your default viewer.",
        AboutDocUnavailable => "This document isn't available in this build yet.",
        AboutDocOpenFailedTitle => "Couldn't open the document",

        // About updates (T-801).
        AboutUpdateSectionTitle => "Updates",
        AboutUpdateSectionDescription => {
            "Check GitHub Releases for a newer Fetchly version. Updates are never downloaded or installed without your approval."
        }
        AboutUpdatePrivacyNote => {
            "Update checks contact GitHub Releases over HTTPS only. Fetchly sends no telemetry or personal data."
        }
        AboutUpdateCurrentVersionLabel => "Current version",
        AboutUpdateAvailableVersionLabel => "Available version",
        AboutUpdateInstalledVersionLabel => "Installed version",
        AboutUpdatePublishedLabel => "Published",
        AboutUpdateCheckButton => "Check for updates",
        AboutUpdateChecking => "Checking for updates…",
        AboutUpdateIdle => "Not checked yet.",
        AboutUpdateUpToDate => "You're up to date.",
        AboutUpdateAvailableTitle => "A new version is available.",
        AboutUpdateReleaseNotesLabel => "Release notes",
        AboutUpdateNoNotes => "No release notes were provided for this update.",
        AboutUpdateDownloadInstall => "Download & install",
        AboutUpdateInstalling => "Downloading and installing the update…",
        AboutUpdateInstalledTitle => "Update installed",
        AboutUpdateInstalledNote => "Restart Fetchly to finish updating to the new version.",
        AboutUpdateDialogTitle => "Install update?",
        AboutUpdateDialogDescription => {
            "Review the release notes below. Fetchly downloads and verifies the signed package and installs it only after you confirm."
        }
        AboutUpdateDialogConfirm => "Install update",
        AboutUpdateErrorCheckTitle => "Couldn't check for updates",
        AboutUpdateErrorNetworkCheck => {
            "Couldn't reach GitHub Releases to check for updates. Check your internet connection and try again."
        }
        AboutUpdateErrorCheckGeneric => "Fetchly couldn't check for updates. Try again later.",
        AboutUpdateErrorInstallTitle => "Couldn't install the update",
        AboutUpdateErrorNetworkInstall => {
            "The update download was interrupted. Check your internet connection and try again."
        }
        AboutUpdateErrorChanged => {
            "The available update changed before installation. Check for updates and approve the new version."
        }
        AboutUpdateErrorInstallGeneric => {
            "The update couldn't be verified or installed. Fetchly didn't apply it; try again later."
        }
    }
}

pub(super) fn close_named(title: &str) -> String {
    format!("Close {title}")
}

pub(super) fn about_content_aria(title: &str) -> String {
    format!("{title} content")
}

pub(super) fn about_page_placeholder(title: &str) -> String {
    format!("{title} page placeholder")
}

pub(super) fn watch_named(title: &str) -> String {
    format!("Watch {title}")
}

pub(super) fn searching_for(query: &str) -> String {
    format!("Searching YouTube for \"{query}\"...")
}

pub(super) fn no_results_for(query: &str) -> String {
    format!("No YouTube videos matched \"{query}\". Try different keywords.")
}

pub(super) fn results_heading(query: &str, count: usize) -> String {
    let noun = if count == 1 { "result" } else { "results" };
    format!("{count} {noun} for \"{query}\"")
}

pub(super) fn watch_thumbnail_alt(title: &str) -> String {
    format!("Thumbnail for {title}")
}

pub(super) fn download_unavailable_aria(reason: &str) -> String {
    format!("Download unavailable: {reason}")
}

pub(super) fn playlist_count(total: u32) -> String {
    if total == 1 {
        "1 entry".to_string()
    } else {
        format!("{total} entries")
    }
}

pub(super) fn truncation_notice(returned: usize, total: u32) -> String {
    format!("Showing the first {returned} of {total} entries.")
}

pub(super) fn playlist_selection_summary(selected: usize, playable: usize) -> String {
    format!("{selected} of {playable} available entries selected")
}

pub(super) fn playlist_entries_aria(title: &str) -> String {
    format!("Entries in {title}")
}

pub(super) fn playlist_select_entry_aria(index: u32, title: &str) -> String {
    format!("Select entry {index}: {title}")
}

pub(super) fn playlist_play_entry_aria(index: u32, title: &str) -> String {
    format!("Play entry {index}: {title}")
}

pub(super) fn playlist_entry_aria(index: u32) -> String {
    format!("Entry {index}")
}

pub(super) fn download_selected_unavailable_aria(reason: &str) -> String {
    format!("Download selected unavailable: {reason}")
}

pub(super) fn download_all_unavailable_aria(reason: &str) -> String {
    format!("Download all unavailable: {reason}")
}

pub(super) fn quality_detail_fallback(cap: u16, effective: u16) -> String {
    format!("Up to {cap}p - this video offers up to {effective}p")
}

pub(super) fn quality_detail_offered(cap: u16, effective: u16) -> String {
    format!("Up to {cap}p - {effective}p offered")
}

pub(super) fn quality_detail_cap(cap: u16) -> String {
    format!("Up to {cap}p")
}

pub(super) fn quality_detail_best_height(effective: u16) -> String {
    format!("Best offered height: {effective}p")
}

pub(super) fn quality_detail_ffmpeg_suffix(base: &str) -> String {
    format!("{base} - requires FFmpeg")
}

pub(super) fn retries_count(count: u32) -> String {
    format!("Retries: {count}")
}

pub(super) fn transferred_of(amount: &str) -> String {
    format!("of {amount}")
}

pub(super) fn group_total_skipped(total: u32, skipped: u32) -> String {
    format!("{total} total · {skipped} skipped")
}

pub(super) fn group_summary_error(title: &str, action: &str) -> String {
    format!("{title} {action} Showing progress from loaded entries.")
}

pub(super) fn download_actions_aria(title: &str) -> String {
    format!("Actions for {title}")
}

pub(super) fn group_actions_aria(title: &str) -> String {
    format!("Playlist actions for {title}")
}

pub(super) fn cancel_named(title: &str) -> String {
    format!("Cancel \"{title}\"?")
}

pub(super) fn group_cancel_scope(active: u32) -> String {
    let noun = if active == 1 {
        "active entry"
    } else {
        "active entries"
    };
    format!(
        "This will cancel {active} {noun} in this playlist. Completed and failed entries stay in place."
    )
}

pub(super) fn toggle_entries_label(expanded: bool, total: usize) -> String {
    let noun = if total == 1 { "entry" } else { "entries" };
    if expanded {
        format!("Hide entries ({total} {noun})")
    } else {
        format!("Show entries ({total} {noun})")
    }
}

pub(super) fn show_more_label(remaining: usize) -> String {
    format!("Show more ({remaining} remaining)")
}

pub(super) fn download_status_line(status: &str) -> String {
    format!("Status: {status}")
}

pub(super) fn library_count_label(total: usize, visible: usize, filtered: bool) -> String {
    let noun = if total == 1 { "item" } else { "items" };
    if filtered {
        format!("Showing {visible} of {total} {noun}")
    } else {
        format!("{total} {noun}")
    }
}

pub(super) fn playlist_badge(id: &str, index: Option<u32>) -> String {
    match index {
        Some(index) => format!("Playlist {id} · #{index}"),
        None => format!("Playlist {id}"),
    }
}

pub(super) fn playlist_index_badge(index: u32) -> String {
    format!("#{index}")
}

pub(super) fn play_aria(title: &str, missing: bool) -> String {
    if missing {
        format!("Play {title} (file missing)")
    } else {
        format!("Play {title}")
    }
}

pub(super) fn open_folder_aria(title: &str, missing: bool) -> String {
    if missing {
        format!("Open folder for {title} (file missing)")
    } else {
        format!("Open folder for {title}")
    }
}

pub(super) fn delete_aria(title: &str, missing: bool) -> String {
    if missing {
        format!("Remove {title} from library")
    } else {
        format!("Delete {title}")
    }
}

pub(super) fn opened_folder_notice(title: Option<&str>) -> String {
    match title {
        Some(title) => format!("Opened folder for \"{title}\"."),
        None => "Opened folder.".to_string(),
    }
}

pub(super) fn opened_player_notice(title: Option<&str>) -> String {
    match title {
        Some(title) => format!("Opened \"{title}\" in the system video player."),
        None => "Opened in the system video player.".to_string(),
    }
}

pub(super) fn removed_notice(title: &str) -> String {
    format!("Removed \"{title}\" from your library.")
}

pub(super) fn deleted_notice(title: &str) -> String {
    format!("Deleted \"{title}\" from your library.")
}

pub(super) fn local_player_video_aria(title: &str) -> String {
    format!("Video player for {title}")
}

pub(super) fn time_of(current: &str, total: &str) -> String {
    format!("{current} of {total}")
}

pub(super) fn player_error_code(code: i64) -> String {
    format!("YouTube error {code}")
}

pub(super) fn playlist_scope_selected(count: usize) -> String {
    if count == 1 {
        "1 selected entry (original numbering kept)".to_string()
    } else {
        format!("{count} selected entries (original numbering kept)")
    }
}

pub(super) fn skip_duplicate_of_index(index: u32) -> String {
    format!("Duplicate of entry {index} in this selection.")
}

pub(super) fn playlist_preview_more_skipped(remaining: usize) -> String {
    format!("And {remaining} more skipped entries.")
}

pub(super) fn playlist_preview_quality_line(preset_label: &str) -> String {
    format!(
        "Quality: {preset_label}. The engine resolves each entry's final title and extension at download time."
    )
}

pub(super) fn playlist_started_status(queued: u32, running: u32, skipped: u32) -> String {
    format!("Queued: {queued} · Running: {running} · Skipped: {skipped}")
}

pub(super) fn playlist_started_message(jobs: u32, skipped: u32) -> String {
    if skipped > 0 {
        format!("{jobs} entries added to Downloads; {skipped} skipped during planning.")
    } else {
        format!("{jobs} entries added to Downloads.")
    }
}

pub(super) fn library_date(year: u32, month: u32, day: u32, time: Option<&str>) -> String {
    let month_name = match month {
        1 => text(MessageKey::MonthJan),
        2 => text(MessageKey::MonthFeb),
        3 => text(MessageKey::MonthMar),
        4 => text(MessageKey::MonthApr),
        5 => text(MessageKey::MonthMay),
        6 => text(MessageKey::MonthJun),
        7 => text(MessageKey::MonthJul),
        8 => text(MessageKey::MonthAug),
        9 => text(MessageKey::MonthSep),
        10 => text(MessageKey::MonthOct),
        11 => text(MessageKey::MonthNov),
        12 => text(MessageKey::MonthDec),
        _ => text(MessageKey::MonthJan),
    };
    let date = format!("{month_name} {day}, {year}");
    match time {
        Some(time) => format!("{date} · {time} UTC"),
        None => date,
    }
}

pub(super) fn sidebar_account_connected_since(date: &str) -> String {
    format!("Signed in since {date}")
}

pub(super) fn notification_download_started_body(title: &str) -> String {
    format!("“{title}” is downloading.")
}

pub(super) fn notification_download_completed_body(title: &str) -> String {
    format!("“{title}” is ready in your library.")
}

pub(super) fn notification_download_failed_body(title: &str, reason: &str) -> String {
    format!("“{title}” failed: {reason}")
}

pub(super) fn notification_playlist_started_body(title: &str) -> String {
    format!("Playlist “{title}” is downloading.")
}

pub(super) fn notification_playlist_completed_body(
    title: &str,
    completed: u32,
    skipped: u32,
) -> String {
    if skipped > 0 {
        format!("“{title}” finished: {completed} completed, {skipped} skipped.")
    } else {
        format!("“{title}” finished: {completed} completed.")
    }
}

pub(super) fn notification_playlist_partial_body(
    title: &str,
    completed: u32,
    failed: u32,
    canceled: u32,
    skipped: u32,
) -> String {
    let mut parts = vec![format!("{completed} completed")];
    if failed > 0 {
        parts.push(format!("{failed} failed"));
    }
    if canceled > 0 {
        parts.push(format!("{canceled} canceled"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    format!("“{title}” finished: {}.", parts.join(", "))
}

pub(super) fn notification_playlist_failed_body(
    title: &str,
    failed: u32,
    canceled: u32,
    skipped: u32,
) -> String {
    let mut parts = vec![format!("{failed} failed")];
    if canceled > 0 {
        parts.push(format!("{canceled} canceled"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} skipped"));
    }
    format!("“{title}” finished with problems: {}.", parts.join(", "))
}
