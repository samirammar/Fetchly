//! Arabic/English dictionary and localization helpers (T-106, T-405, T-602).
//!
//! Every user-visible UI string lives in `en.rs`/`ar.rs` behind a
//! [`MessageKey`]. Both language modules implement an exhaustive `match` over
//! the key enum, so a missing translation is a compile error. Parameterized
//! copy lives in paired formatting helpers in the language modules and is
//! exposed through the wrappers below.
//!
//! The T-405 error catalog API (`error_message`, `error_action`, `error_copy`,
//! `translate_message_key`, `translate_action_key`, ...) is preserved and now
//! backed by the same dictionary.
//!
//! DOM helpers (`lang`/`dir` attributes) are applied in the WASM build, so
//! native builds allow unused items in this module.

#![allow(dead_code)]

use fetchly_shared::{ErrorCode, Language};
use leptos::prelude::{Get, Signal};

mod ar;
mod en;

/// UI locale alias used across the i18n helpers.
pub type Locale = Language;

/// Text direction for the document (`ltr` or `rtl`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Left-to-right (English).
    Ltr,
    /// Right-to-left (Arabic).
    Rtl,
}

impl Direction {
    /// Value written to the document element's `dir` attribute.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ltr => "ltr",
            Self::Rtl => "rtl",
        }
    }
}

/// Direction associated with a UI language.
pub const fn direction_for(language: Language) -> Direction {
    match language {
        Language::Ar => Direction::Rtl,
        Language::En => Direction::Ltr,
    }
}

/// BCP-47 language tag written to the document element's `lang` attribute.
pub const fn lang_code(language: Language) -> &'static str {
    match language {
        Language::Ar => "ar",
        Language::En => "en",
    }
}

/// Every user-visible UI message key (T-602).
///
/// The variant names are grouped by feature; the `text` matches in `en.rs` and
/// `ar.rs` are exhaustive so no key can ship without both translations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MessageKey {
    ErrInvalidInput,
    ErrInvalidUrl,
    ErrNotFound,
    ErrVideoUnavailable,
    ErrVideoPrivate,
    ErrVideoDeleted,
    ErrGeoBlocked,
    ErrLiveUnsupported,
    ErrPlaylistEmpty,
    ErrPlaylistUnavailable,
    ErrNetwork,
    ErrEngineTimeout,
    ErrCanceled,
    ErrEngineNotInstalled,
    ErrFfmpegNotInstalled,
    ErrEngineNotExecutable,
    ErrEngineProcessFailed,
    ErrEngineParseError,
    ErrEngineIoError,
    ErrYoutubeSignInRequired,
    ErrDiskFull,
    ErrPermissionDenied,
    ErrFileExists,
    ErrPathOutsideRoot,
    ErrDuplicateDownload,
    ErrInvalidStateTransition,
    ErrDatabaseError,
    ErrSettingsInvalid,
    ErrInternal,
    ActionFixInput,
    ActionRefresh,
    ActionTryAnotherVideo,
    ActionWaitForCompletion,
    ActionCheckConnection,
    ActionRetry,
    ActionOpenSettings,
    ActionTryLater,
    ActionFreeSpace,
    ActionCheckPermissions,
    ActionChangeDestination,
    ActionOpenDownloads,
    DownloadFailedGeneric,
    CommonWorking,
    CommonLoading,
    CommonDismissMessage,
    CommonClose,
    CommonCancel,
    CommonRetry,
    CommonDismiss,
    CommonProgress,
    CommonOpen,
    CommonOpenDownloads,
    CommonOpenSettings,
    CommonOpenWatch,
    UnitByte,
    UnitKilobyte,
    UnitMegabyte,
    UnitGigabyte,
    UnitPerSecond,
    UnitSeconds,
    UnitMinutes,
    UnitHours,
    ShellBrandHomeAria,
    ShellPrimaryNavAria,
    ShellSidebarAccountConnectedNote,
    ShellSidebarAccountSignedOutNote,
    ShellSidebarAccountSignOut,
    ShellLoadingSettings,
    ShellThemeGroupAria,
    ShellThemeSystem,
    ShellThemeLight,
    ShellThemeDark,
    ShellLanguageGroupAria,
    LanguageNameEnglish,
    LanguageNameArabic,
    ShellSettingsUnavailable,
    ShellPreferenceNotSaved,
    NavHome,
    NavWatch,
    NavPlaylist,
    NavDownloads,
    NavLibrary,
    NavSettings,
    NavAbout,
    RouteHomeDescription,
    RouteWatchDescription,
    RoutePlaylistDescription,
    RouteDownloadsDescription,
    RouteLibraryDescription,
    RouteSettingsDescription,
    RouteAboutDescription,
    AboutEyebrow,
    UntitledVideo,
    UnknownChannel,
    UntitledPlaylist,
    UntitledEntry,
    HomeTitle,
    HomeDescription,
    HomeSearchSectionAria,
    HomeInputLabel,
    HomeInputPlaceholder,
    HomeInputHintEmpty,
    HomeInputHintUrl,
    HomeInputHintSearch,
    HomeSubmitGo,
    HomeSubmitOpen,
    HomeSubmitSearch,
    HomeSubmitChecking,
    HomeEmptyInputError,
    HomeInvalidUrlError,
    HomeResultsSectionAria,
    HomeIdleTitle,
    HomeIdleDescription,
    HomeCancelSearch,
    HomeNoResultsTitle,
    SearchErrorTitleInvalidInput,
    SearchErrorTitleInvalidUrl,
    SearchErrorTitleNetwork,
    SearchErrorTitleTimeout,
    SearchErrorTitleCanceled,
    SearchErrorTitleEngineNotInstalled,
    SearchErrorTitleEngineNotExecutable,
    SearchErrorTitleEngineProcessFailed,
    SearchErrorTitleEngineParseError,
    SearchErrorTitleEngineIoError,
    SearchErrorTitleSignIn,
    SearchErrorTitleInternal,
    SearchErrorTitleGeneric,
    SearchErrorGuidanceInvalidInput,
    SearchErrorGuidanceInvalidUrl,
    SearchErrorGuidanceNetwork,
    SearchErrorGuidanceRetry,
    SearchErrorGuidanceEngineNotInstalled,
    SearchErrorGuidanceEngineNotExecutable,
    SearchErrorGuidanceSignIn,
    SearchResultsAria,
    SearchResultWatch,
    HomeQuickLinksAria,
    HomeQuickLinksTitle,
    HomeQuickDownloadsDesc,
    HomeQuickLibraryDesc,
    WatchEmptyInputError,
    WatchDurationNotAvailable,
    WatchStatusAvailable,
    WatchStatusLiveNow,
    WatchStatusScheduled,
    WatchStatusUnavailable,
    WatchNoticeLive,
    WatchNoticeScheduled,
    WatchNoticeUnavailable,
    WatchDownloadDisabledNoFormats,
    WatchDownloadDisabledNotWired,
    WatchNoQualitiesReported,
    WatchAudioOnlyAvailable,
    WatchAudioOnlyUnavailable,
    WatchMuxingNote,
    WatchInvalidVideoLinkError,
    WatchInvalidPlaylistLinkError,
    WatchLoadingInfo,
    WatchDurationLabel,
    WatchQualitiesLabel,
    WatchAudioLabel,
    WatchOpenOnYouTube,
    WatchCouldntOpenYouTube,
    WatchEmptySectionAria,
    WatchEmptyTitle,
    WatchEmptyDescription,
    WatchPlayerSectionAria,
    WatchInfoSectionAria,
    WatchActionsSectionAria,
    WatchPageTitle,
    WatchPageDescription,
    WatchUrlSectionAria,
    WatchUrlLabel,
    WatchUrlHint,
    WatchDownloadUnavailableUntilLoaded,
    WatchDownloadLabel,
    QualityLabelBest,
    QualityLabel1080,
    QualityLabel720,
    QualityLabel480,
    QualityLabel360,
    QualityLabelAudio,
    PresetBest,
    PresetUpTo1080,
    PresetUpTo720,
    PresetUpTo480,
    PresetUpTo360,
    PresetAudioOnly,
    QualityHeightCapNote,
    QualityAudioOnlyNote,
    QualityFfmpegNote,
    QualityMuxingNote,
    PlaylistQualityNote,
    QualityDetailAudio,
    QualityDetailBest,
    QualityUnavailableLive,
    QualityUnavailableScheduled,
    QualityUnavailableVideo,
    QualityUnavailableNoFormats,
    QualityUnavailableHeightCap,
    QualityUnavailableAudioOnly,
    PlaylistPlaceholder,
    PlaylistLoading,
    PlaylistNoPlayableHint,
    PlaylistNoSelectionError,
    PlaylistNoSelectionHint,
    PlaylistDownloadSelected,
    PlaylistDownloadAll,
    PlaylistSelectionGroupAria,
    PlaylistSelectAll,
    PlaylistSelectAllUnavailable,
    PlaylistClearAll,
    PlaylistClearAllUnavailable,
    PlaylistNowPlaying,
    PlaylistPageTitle,
    PlaylistPageDescription,
    PlaylistEmptySectionAria,
    PlaylistEmptyTitle,
    PlaylistEmptyDescription,
    PlaylistUnavailableDeleted,
    PlaylistUnavailablePrivate,
    PlaylistUnavailableMissingId,
    PlaylistUnavailableGeneric,
    DownloadStatusQueued,
    DownloadStatusDownloading,
    DownloadStatusCompleted,
    DownloadStatusFailed,
    DownloadStatusPaused,
    DownloadStatusCanceled,
    DownloadStageMuxing,
    DownloadStageProcessing,
    DownloadUntitled,
    DownloadNoteQueued,
    DownloadNotePaused,
    DownloadNoteCanceled,
    DownloadNoteCompleted,
    DownloadRetryLimitReached,
    DownloadStatsTransferred,
    DownloadStatsSpeed,
    DownloadStatsEta,
    DownloadActionPause,
    DownloadActionResume,
    DownloadActionRetryFailed,
    DownloadFilterAll,
    DownloadFilterActive,
    DownloadFilterCompleted,
    DownloadFilterFailed,
    DownloadsEmptyAllTitle,
    DownloadsEmptyAllDescription,
    DownloadsEmptyActiveTitle,
    DownloadsEmptyActiveDescription,
    DownloadsEmptyCompletedTitle,
    DownloadsEmptyCompletedDescription,
    DownloadsEmptyFailedTitle,
    DownloadsEmptyFailedDescription,
    DownloadsPageTitle,
    DownloadsActionFailed,
    DownloadsLoadingAria,
    DownloadsEmptySectionAria,
    DownloadsTabsAria,
    DownloadsShowAll,
    CancelDialogTitle,
    CancelDialogDescription,
    CancelDialogKeep,
    CancelDialogConfirm,
    GroupCancelDialogTitle,
    GroupCancelDialogDescription,
    GroupCancelConfirm,
    GroupPlaylistProgress,
    GroupCountersAria,
    GroupCounterRunning,
    GroupCounterQueued,
    GroupCounterPaused,
    GroupCounterCompleted,
    GroupCounterFailed,
    GroupCounterCanceled,
    GroupCounterSkipped,
    GroupSummaryLoading,
    GroupRetrySummary,
    GroupRetryLimitNote,
    GroupEmptyEntries,
    GroupEntryProgress,
    GroupNotePaused,
    GroupNoteCompleted,
    GroupEntryRetryLimit,
    LibraryPageTitle,
    LibraryPageDescription,
    LibraryDeleteModalTitle,
    LibraryActionErrorTitle,
    LibraryRefreshErrorTitle,
    LibraryDismissNoticeAria,
    LibraryLoadingAria,
    LibraryControlsAria,
    LibrarySearchFilterAria,
    LibrarySearchLabel,
    LibrarySearchPlaceholder,
    LibraryClearSearchAria,
    LibraryAllPlaylists,
    LibraryClearFilters,
    LibraryRefreshAria,
    LibraryRefreshLabel,
    LibraryRefreshing,
    LibraryLiveUnavailable,
    LibraryLocalPlayerAria,
    LibraryEmptyTitle,
    LibraryEmptyDescription,
    LibraryNoMatchesTitle,
    LibraryNoMatchesDescription,
    LibraryItemsAria,
    LibrarySizeLabel,
    LibraryDownloadedLabel,
    LibraryMissingNote,
    LibraryOpenFolder,
    LibraryPlay,
    LibraryDelete,
    LibraryRemove,
    LibraryStatusAvailable,
    LibraryStatusMissing,
    LibraryDeleteMissingTitle,
    LibraryDeleteTitle,
    LibraryDeleteMissingDescription,
    LibraryDeleteDescription,
    LibraryDeleteMissingConfirm,
    LibraryDeleteConfirm,
    LibraryDeleteTargetLabel,
    LibraryDeleteWorking,
    MonthJan,
    MonthFeb,
    MonthMar,
    MonthApr,
    MonthMay,
    MonthJun,
    MonthJul,
    MonthAug,
    MonthSep,
    MonthOct,
    MonthNov,
    MonthDec,
    LocalPlayerBack,
    LocalPlayerEyebrow,
    LocalPlayerLoadingItem,
    LocalPlayerClose,
    LocalPlayerLoadingAria,
    LocalPlayerLoadingDetails,
    LocalPlayerMissingFileTitle,
    LocalPlayerMissingFileMessage,
    LocalPlayerNotFoundTitle,
    LocalPlayerNotFoundMessage,
    LocalPlayerInvalidIdTitle,
    LocalPlayerInvalidIdMessage,
    LocalPlayerMediaErrorTitle,
    LocalPlayerMediaErrorMessage,
    LocalPlayerLibraryErrorTitle,
    LocalPlayerLibraryErrorMessage,
    LocalPlayerMediaErrorInterrupted,
    LocalPlayerMediaErrorRead,
    LocalPlayerMediaErrorDamaged,
    LocalPlayerMediaErrorUnsupported,
    LocalPlayerMediaErrorGeneric,
    LocalPlayerItemDetailsAria,
    LocalPlayerLoadingVideo,
    LocalPlayerLoadingVideoText,
    LocalPlayerControlsAria,
    LocalPlayerMute,
    LocalPlayerUnmute,
    LocalPlayerSeek,
    LocalPlayerPlaybackTimeAria,
    LocalPlayerVolume,
    LocalPlayerFullscreen,
    LocalPlayerExitFullscreen,
    LocalPlayerPlayRejected,
    LocalPlayerBuffering,
    SettingsErrorConcurrency,
    SettingsErrorPathControl,
    SettingsErrorPathWhitespace,
    SettingsErrorPathAbsolute,
    SettingsErrorPathRoot,
    SettingsEngineWarningInvalidCustomPath,
    SettingsEngineWarningVersionProbeFailed,
    SettingsEngineWarningVersionUnrecognized,
    SettingsEngineWarningYtDlpVersionOld,
    SettingsEngineWarningUnknown,
    SettingsEngineSetupGuidance,
    SettingsEngineStatusSavedPathsNote,
    SettingsYtDlpAvailableGuidance,
    SettingsYtDlpMissingGuidance,
    SettingsYtDlpNotExecutableGuidance,
    SettingsFfmpegAvailableGuidance,
    SettingsFfmpegMissingGuidance,
    SettingsFfmpegNotExecutableGuidance,
    SettingsEngineStateAvailable,
    SettingsEngineStateMissing,
    SettingsEngineStateNotExecutable,
    SettingsDefaultDownloadDirLabel,
    SettingsAutoDetectEngineLabel,
    SettingsQualityNoteBest,
    SettingsQualityNote1080,
    SettingsQualityNote720,
    SettingsQualityNote480,
    SettingsQualityNote360,
    SettingsQualityNoteAudio,
    SettingsLoadErrorTitle,
    SettingsSaveErrorTitle,
    SettingsPickerErrorTitle,
    SettingsEngineStatusErrorTitle,
    SettingsEngineRefreshErrorTitle,
    SettingsSavedNotice,
    SettingsSavedEngineNotice,
    SettingsThemeNoteSystem,
    SettingsThemeNoteLight,
    SettingsThemeNoteDark,
    SettingsPageDescription,
    SettingsGeneralTitle,
    SettingsGeneralDescription,
    SettingsAppearanceLanguageLegend,
    SettingsLanguageLabel,
    SettingsLanguageEnglishNote,
    SettingsLanguageArabicNote,
    SettingsLanguageHint,
    SettingsThemeLabel,
    SettingsThemeHint,
    SettingsDownloadsSectionDescription,
    SettingsDownloadPreferencesLegend,
    SettingsDownloadFolderLabel,
    SettingsDownloadFolderPlaceholder,
    SettingsChooseFolder,
    SettingsResetDefault,
    SettingsDownloadFolderHint,
    SettingsSavedPrefix,
    SettingsDefaultQualityLabel,
    SettingsDefaultQualityHint,
    SettingsConcurrencyLabel,
    SettingsConcurrencyHint,
    SettingsNotificationsLabel,
    SettingsNotificationsHint,
    SettingsEnginesTitle,
    SettingsEnginesDescription,
    SettingsEnginePathsLegend,
    SettingsYtDlpPathLabel,
    SettingsYtDlpPlaceholder,
    SettingsChooseFile,
    SettingsClear,
    SettingsYtDlpHint,
    SettingsFfmpegPathLabel,
    SettingsFfmpegPlaceholder,
    SettingsFfmpegHint,
    SettingsEngineStatusTitle,
    SettingsRefreshEngines,
    SettingsEngineVersionPrefix,
    SettingsRefreshingEngineStatus,
    SettingsCheckingEngineStatus,
    SettingsEngineUnavailable,
    SettingsUnsavedChanges,
    SettingsDiscardChanges,
    SettingsSaveChanges,
    PlayerStateUnstarted,
    PlayerStateEnded,
    PlayerStatePlaying,
    PlayerStatePaused,
    PlayerStateBuffering,
    PlayerStateVideoCued,
    PlayerStateUnknown,
    PlayerConnectionIdle,
    PlayerConnectionLoadingEmbed,
    PlayerConnectionListening,
    PlayerConnectionConnected,
    PlayerConnectionTimedOut,
    PlayerErrorInvalidVideoIdTitle,
    PlayerErrorInvalidVideoIdGuidance,
    PlayerErrorInvalidRequestTitle,
    PlayerErrorInvalidRequestGuidance,
    PlayerErrorHtml5PlayerTitle,
    PlayerErrorHtml5PlayerGuidance,
    PlayerErrorVideoNotFoundTitle,
    PlayerErrorVideoNotFoundGuidance,
    PlayerErrorEmbeddingDisabledTitle,
    PlayerErrorEmbeddingDisabledGuidance,
    PlayerErrorOriginConfigurationTitle,
    PlayerErrorOriginConfigurationGuidance,
    PlayerErrorConnectionTimeoutTitle,
    PlayerErrorConnectionTimeoutGuidance,
    PlayerErrorBridgeUnavailableTitle,
    PlayerErrorBridgeUnavailableGuidance,
    PlayerErrorUnknownTitle,
    PlayerErrorUnknownGuidance,
    PlayerSectionAria,
    PlayerControlsAria,
    PlayerVolumeLevelAria,
    DownloadDialogTitle,
    DownloadDialogDescription,
    ExistingFilesNote,
    ExistingDownloadsLookupErrorNote,
    SettingsFallbackNote,
    DownloadStartedTitle,
    QualityHeading,
    DownloadDialogNotReady,
    DownloadDialogVideoEyebrow,
    DownloadDialogDestinationHeading,
    DownloadDialogFolderLabel,
    DownloadDialogFileNameLabel,
    DownloadDialogUnavailable,
    DownloadDialogCheckingExisting,
    DownloadDialogBlockedNote,
    DuplicateActiveRunning,
    DuplicateActiveQueued,
    DuplicateActivePaused,
    DuplicateActiveGeneric,
    DuplicateCompleted,
    DownloadStartQueuedMessage,
    DownloadStartRunningMessage,
    DownloadStartCompletedMessage,
    DownloadStartPausedMessage,
    DownloadStartFailedMessage,
    DownloadStartCanceledMessage,
    PlaylistStartDialogTitle,
    PlaylistStartDialogDescription,
    PlaylistPreviewLoading,
    PlaylistAllSkippedNote,
    PlaylistStartedTitle,
    SkipUnavailable,
    SkipLiveStream,
    SkipMissingVideoId,
    SkipDuplicateInPlaylist,
    SkipAlreadyInLibrary,
    SkipActiveDownload,
    SkipCompletedDownload,
    SkipUnavailableDeleted,
    SkipUnavailablePrivate,
    SkipUnavailableMissingId,
    SkipUnavailableGeneric,
    SkipNoValidVideoId,
    SkipDuplicateGeneric,
    SkipAlreadySavedLibrary,
    SkipActiveDownloadDetail,
    SkipCompletedDetail,
    PlaylistScopeAll,
    PlaylistDialogNotReady,
    PlaylistPreviewHeading,
    PlaylistPreviewRetry,
    PlaylistPreviewFolderFallback,
    PlaylistPreviewWillDownload,
    PlaylistPreviewWillSkip,
    PlaylistPreviewSelected,
    PlaylistPreviewSkippedReasons,
    PlaylistPreviewSkippedEntries,
    PlaylistPreviewPlaylistFolder,
    NotificationRegionAria,
    NotificationStartedTitle,
    NotificationCompletedTitle,
    NotificationFailedTitle,
    NotificationPlaylistStartedTitle,
    NotificationPlaylistCompletedTitle,
    NotificationPlaylistPartialTitle,
    NotificationPlaylistFailedTitle,
    NotificationOpenLibrary,
    NotificationSystemDownloadCompletedTitle,
    NotificationSystemDownloadFailedTitle,
    NotificationSystemPlaylistCompletedTitle,
    NotificationSystemPlaylistPartialTitle,
    NotificationSystemPlaylistFailedTitle,
    AboutAppSectionTitle,
    AboutAppDescription,
    AboutAppVersionLabel,
    AboutAppIdentifierLabel,
    AboutLicenseLabel,
    AboutLicenseValue,
    AboutEnginesSectionTitle,
    AboutEnginesSectionDescription,
    AboutSystemSectionTitle,
    AboutSystemOsLabel,
    AboutSystemOsVersionLabel,
    AboutSystemArchitectureLabel,
    AboutSystemWebViewLabel,
    AboutSystemUnknown,
    AboutDiagnosticsSectionTitle,
    AboutDiagnosticsSectionDescription,
    AboutDiagnosticsLoading,
    AboutDiagnosticsLoadErrorTitle,
    AboutCopyDiagnostics,
    AboutDiagnosticsCopied,
    AboutDiagnosticsCopyFailed,
    AboutOpenLogsFolder,
    AboutLogsFolderOpened,
    AboutLogsFolderFailedTitle,
    AboutDiagnosticsReportLabel,
    AboutDiagnosticsReportHint,
    AboutDiagnosticsPrivacyNote,
    AboutShortcutsSectionTitle,
    AboutShortcutsSectionDescription,
    AboutShortcutScopeLabel,
    AboutShortcutScopeWatch,
    AboutShortcutScopeLibrary,
    AboutShortcutScopeBoth,
    AboutShortcutKeySpace,
    AboutShortcutKeyArrowLeft,
    AboutShortcutKeyArrowRight,
    AboutShortcutKeyM,
    AboutShortcutPlayPauseTitle,
    AboutShortcutPlayPauseDescription,
    AboutShortcutSeekBackTitle,
    AboutShortcutSeekBackDescription,
    AboutShortcutSeekForwardTitle,
    AboutShortcutSeekForwardDescription,
    AboutShortcutMuteTitle,
    AboutShortcutMuteDescription,
    AboutDocsSectionTitle,
    AboutDocsSectionDescription,
    AboutDocUserGuide,
    AboutDocUserGuideDescription,
    AboutDocUsagePolicy,
    AboutDocUsagePolicyDescription,
    AboutDocThirdPartyLicenses,
    AboutDocThirdPartyLicensesDescription,
    AboutDocEngineSetup,
    AboutDocEngineSetupDescription,
    AboutDocKeyboardShortcuts,
    AboutDocKeyboardShortcutsDescription,
    AboutDocOpening,
    AboutDocOpened,
    AboutDocUnavailable,
    AboutDocOpenFailedTitle,
    AboutUpdateSectionTitle,
    AboutUpdateSectionDescription,
    AboutUpdatePrivacyNote,
    AboutUpdateCurrentVersionLabel,
    AboutUpdateAvailableVersionLabel,
    AboutUpdateInstalledVersionLabel,
    AboutUpdatePublishedLabel,
    AboutUpdateCheckButton,
    AboutUpdateChecking,
    AboutUpdateIdle,
    AboutUpdateUpToDate,
    AboutUpdateAvailableTitle,
    AboutUpdateReleaseNotesLabel,
    AboutUpdateNoNotes,
    AboutUpdateDownloadInstall,
    AboutUpdateInstalling,
    AboutUpdateInstalledTitle,
    AboutUpdateInstalledNote,
    AboutUpdateDialogTitle,
    AboutUpdateDialogDescription,
    AboutUpdateDialogConfirm,
    AboutUpdateErrorCheckTitle,
    AboutUpdateErrorNetworkCheck,
    AboutUpdateErrorCheckGeneric,
    AboutUpdateErrorInstallTitle,
    AboutUpdateErrorNetworkInstall,
    AboutUpdateErrorChanged,
    AboutUpdateErrorInstallGeneric,
    SettingsYouTubeAccountTitle,
    SettingsYouTubeAccountDescription,
    SettingsYouTubeAccountConnected,
    SettingsYouTubeAccountDisconnected,
    SettingsYouTubeAccountLoading,
    SettingsYouTubeAccountConnectedNote,
    SettingsYouTubeAccountDisconnectedNote,
    SettingsYouTubeAccountSignIn,
    SettingsYouTubeAccountDisconnect,
    SettingsYouTubeAccountOpened,
    SettingsYouTubeAccountNotCompleted,
    SettingsYouTubeAccountConnectedNotice,
    SettingsYouTubeAccountDisconnectedNotice,
    SettingsYouTubeAccountActionErrorTitle,
    SettingsYouTubeAccountPrivacyNote,
    WatchPrivateSignInHint,
    WatchPrivateAccessNote,
    WatchPrivateSignInAction,
    WatchPrivateSignInConnected,
    WatchPrivateSignInPending,
    WatchPrivateAccountErrorTitle,
}

impl MessageKey {
    /// Every key in the dictionary (used by key-coverage tests).
    pub const ALL: &'static [MessageKey] = &[
        MessageKey::ErrInvalidInput,
        MessageKey::ErrInvalidUrl,
        MessageKey::ErrNotFound,
        MessageKey::ErrVideoUnavailable,
        MessageKey::ErrVideoPrivate,
        MessageKey::ErrVideoDeleted,
        MessageKey::ErrGeoBlocked,
        MessageKey::ErrLiveUnsupported,
        MessageKey::ErrPlaylistEmpty,
        MessageKey::ErrPlaylistUnavailable,
        MessageKey::ErrNetwork,
        MessageKey::ErrEngineTimeout,
        MessageKey::ErrCanceled,
        MessageKey::ErrEngineNotInstalled,
        MessageKey::ErrFfmpegNotInstalled,
        MessageKey::ErrEngineNotExecutable,
        MessageKey::ErrEngineProcessFailed,
        MessageKey::ErrEngineParseError,
        MessageKey::ErrEngineIoError,
        MessageKey::ErrYoutubeSignInRequired,
        MessageKey::ErrDiskFull,
        MessageKey::ErrPermissionDenied,
        MessageKey::ErrFileExists,
        MessageKey::ErrPathOutsideRoot,
        MessageKey::ErrDuplicateDownload,
        MessageKey::ErrInvalidStateTransition,
        MessageKey::ErrDatabaseError,
        MessageKey::ErrSettingsInvalid,
        MessageKey::ErrInternal,
        MessageKey::ActionFixInput,
        MessageKey::ActionRefresh,
        MessageKey::ActionTryAnotherVideo,
        MessageKey::ActionWaitForCompletion,
        MessageKey::ActionCheckConnection,
        MessageKey::ActionRetry,
        MessageKey::ActionOpenSettings,
        MessageKey::ActionTryLater,
        MessageKey::ActionFreeSpace,
        MessageKey::ActionCheckPermissions,
        MessageKey::ActionChangeDestination,
        MessageKey::ActionOpenDownloads,
        MessageKey::DownloadFailedGeneric,
        MessageKey::CommonWorking,
        MessageKey::CommonLoading,
        MessageKey::CommonDismissMessage,
        MessageKey::CommonClose,
        MessageKey::CommonCancel,
        MessageKey::CommonRetry,
        MessageKey::CommonDismiss,
        MessageKey::CommonProgress,
        MessageKey::CommonOpen,
        MessageKey::CommonOpenDownloads,
        MessageKey::CommonOpenSettings,
        MessageKey::CommonOpenWatch,
        MessageKey::UnitByte,
        MessageKey::UnitKilobyte,
        MessageKey::UnitMegabyte,
        MessageKey::UnitGigabyte,
        MessageKey::UnitPerSecond,
        MessageKey::UnitSeconds,
        MessageKey::UnitMinutes,
        MessageKey::UnitHours,
        MessageKey::ShellBrandHomeAria,
        MessageKey::ShellPrimaryNavAria,
        MessageKey::ShellSidebarAccountConnectedNote,
        MessageKey::ShellSidebarAccountSignedOutNote,
        MessageKey::ShellSidebarAccountSignOut,
        MessageKey::ShellLoadingSettings,
        MessageKey::ShellThemeGroupAria,
        MessageKey::ShellThemeSystem,
        MessageKey::ShellThemeLight,
        MessageKey::ShellThemeDark,
        MessageKey::ShellLanguageGroupAria,
        MessageKey::LanguageNameEnglish,
        MessageKey::LanguageNameArabic,
        MessageKey::ShellSettingsUnavailable,
        MessageKey::ShellPreferenceNotSaved,
        MessageKey::NavHome,
        MessageKey::NavWatch,
        MessageKey::NavPlaylist,
        MessageKey::NavDownloads,
        MessageKey::NavLibrary,
        MessageKey::NavSettings,
        MessageKey::NavAbout,
        MessageKey::RouteHomeDescription,
        MessageKey::RouteWatchDescription,
        MessageKey::RoutePlaylistDescription,
        MessageKey::RouteDownloadsDescription,
        MessageKey::RouteLibraryDescription,
        MessageKey::RouteSettingsDescription,
        MessageKey::RouteAboutDescription,
        MessageKey::AboutEyebrow,
        MessageKey::UntitledVideo,
        MessageKey::UnknownChannel,
        MessageKey::UntitledPlaylist,
        MessageKey::UntitledEntry,
        MessageKey::HomeTitle,
        MessageKey::HomeDescription,
        MessageKey::HomeSearchSectionAria,
        MessageKey::HomeInputLabel,
        MessageKey::HomeInputPlaceholder,
        MessageKey::HomeInputHintEmpty,
        MessageKey::HomeInputHintUrl,
        MessageKey::HomeInputHintSearch,
        MessageKey::HomeSubmitGo,
        MessageKey::HomeSubmitOpen,
        MessageKey::HomeSubmitSearch,
        MessageKey::HomeSubmitChecking,
        MessageKey::HomeEmptyInputError,
        MessageKey::HomeInvalidUrlError,
        MessageKey::HomeResultsSectionAria,
        MessageKey::HomeIdleTitle,
        MessageKey::HomeIdleDescription,
        MessageKey::HomeCancelSearch,
        MessageKey::HomeNoResultsTitle,
        MessageKey::SearchErrorTitleInvalidInput,
        MessageKey::SearchErrorTitleInvalidUrl,
        MessageKey::SearchErrorTitleNetwork,
        MessageKey::SearchErrorTitleTimeout,
        MessageKey::SearchErrorTitleCanceled,
        MessageKey::SearchErrorTitleEngineNotInstalled,
        MessageKey::SearchErrorTitleEngineNotExecutable,
        MessageKey::SearchErrorTitleEngineProcessFailed,
        MessageKey::SearchErrorTitleEngineParseError,
        MessageKey::SearchErrorTitleEngineIoError,
        MessageKey::SearchErrorTitleSignIn,
        MessageKey::SearchErrorTitleInternal,
        MessageKey::SearchErrorTitleGeneric,
        MessageKey::SearchErrorGuidanceInvalidInput,
        MessageKey::SearchErrorGuidanceInvalidUrl,
        MessageKey::SearchErrorGuidanceNetwork,
        MessageKey::SearchErrorGuidanceRetry,
        MessageKey::SearchErrorGuidanceEngineNotInstalled,
        MessageKey::SearchErrorGuidanceEngineNotExecutable,
        MessageKey::SearchErrorGuidanceSignIn,
        MessageKey::SearchResultsAria,
        MessageKey::SearchResultWatch,
        MessageKey::HomeQuickLinksAria,
        MessageKey::HomeQuickLinksTitle,
        MessageKey::HomeQuickDownloadsDesc,
        MessageKey::HomeQuickLibraryDesc,
        MessageKey::WatchEmptyInputError,
        MessageKey::WatchDurationNotAvailable,
        MessageKey::WatchStatusAvailable,
        MessageKey::WatchStatusLiveNow,
        MessageKey::WatchStatusScheduled,
        MessageKey::WatchStatusUnavailable,
        MessageKey::WatchNoticeLive,
        MessageKey::WatchNoticeScheduled,
        MessageKey::WatchNoticeUnavailable,
        MessageKey::WatchDownloadDisabledNoFormats,
        MessageKey::WatchDownloadDisabledNotWired,
        MessageKey::WatchNoQualitiesReported,
        MessageKey::WatchAudioOnlyAvailable,
        MessageKey::WatchAudioOnlyUnavailable,
        MessageKey::WatchMuxingNote,
        MessageKey::WatchInvalidVideoLinkError,
        MessageKey::WatchInvalidPlaylistLinkError,
        MessageKey::WatchLoadingInfo,
        MessageKey::WatchDurationLabel,
        MessageKey::WatchQualitiesLabel,
        MessageKey::WatchAudioLabel,
        MessageKey::WatchOpenOnYouTube,
        MessageKey::WatchCouldntOpenYouTube,
        MessageKey::WatchEmptySectionAria,
        MessageKey::WatchEmptyTitle,
        MessageKey::WatchEmptyDescription,
        MessageKey::WatchPlayerSectionAria,
        MessageKey::WatchInfoSectionAria,
        MessageKey::WatchActionsSectionAria,
        MessageKey::WatchPageTitle,
        MessageKey::WatchPageDescription,
        MessageKey::WatchUrlSectionAria,
        MessageKey::WatchUrlLabel,
        MessageKey::WatchUrlHint,
        MessageKey::WatchDownloadUnavailableUntilLoaded,
        MessageKey::WatchDownloadLabel,
        MessageKey::QualityLabelBest,
        MessageKey::QualityLabel1080,
        MessageKey::QualityLabel720,
        MessageKey::QualityLabel480,
        MessageKey::QualityLabel360,
        MessageKey::QualityLabelAudio,
        MessageKey::PresetBest,
        MessageKey::PresetUpTo1080,
        MessageKey::PresetUpTo720,
        MessageKey::PresetUpTo480,
        MessageKey::PresetUpTo360,
        MessageKey::PresetAudioOnly,
        MessageKey::QualityHeightCapNote,
        MessageKey::QualityAudioOnlyNote,
        MessageKey::QualityFfmpegNote,
        MessageKey::QualityMuxingNote,
        MessageKey::PlaylistQualityNote,
        MessageKey::QualityDetailAudio,
        MessageKey::QualityDetailBest,
        MessageKey::QualityUnavailableLive,
        MessageKey::QualityUnavailableScheduled,
        MessageKey::QualityUnavailableVideo,
        MessageKey::QualityUnavailableNoFormats,
        MessageKey::QualityUnavailableHeightCap,
        MessageKey::QualityUnavailableAudioOnly,
        MessageKey::PlaylistPlaceholder,
        MessageKey::PlaylistLoading,
        MessageKey::PlaylistNoPlayableHint,
        MessageKey::PlaylistNoSelectionError,
        MessageKey::PlaylistNoSelectionHint,
        MessageKey::PlaylistDownloadSelected,
        MessageKey::PlaylistDownloadAll,
        MessageKey::PlaylistSelectionGroupAria,
        MessageKey::PlaylistSelectAll,
        MessageKey::PlaylistSelectAllUnavailable,
        MessageKey::PlaylistClearAll,
        MessageKey::PlaylistClearAllUnavailable,
        MessageKey::PlaylistNowPlaying,
        MessageKey::PlaylistPageTitle,
        MessageKey::PlaylistPageDescription,
        MessageKey::PlaylistEmptySectionAria,
        MessageKey::PlaylistEmptyTitle,
        MessageKey::PlaylistEmptyDescription,
        MessageKey::PlaylistUnavailableDeleted,
        MessageKey::PlaylistUnavailablePrivate,
        MessageKey::PlaylistUnavailableMissingId,
        MessageKey::PlaylistUnavailableGeneric,
        MessageKey::DownloadStatusQueued,
        MessageKey::DownloadStatusDownloading,
        MessageKey::DownloadStatusCompleted,
        MessageKey::DownloadStatusFailed,
        MessageKey::DownloadStatusPaused,
        MessageKey::DownloadStatusCanceled,
        MessageKey::DownloadStageMuxing,
        MessageKey::DownloadStageProcessing,
        MessageKey::DownloadUntitled,
        MessageKey::DownloadNoteQueued,
        MessageKey::DownloadNotePaused,
        MessageKey::DownloadNoteCanceled,
        MessageKey::DownloadNoteCompleted,
        MessageKey::DownloadRetryLimitReached,
        MessageKey::DownloadStatsTransferred,
        MessageKey::DownloadStatsSpeed,
        MessageKey::DownloadStatsEta,
        MessageKey::DownloadActionPause,
        MessageKey::DownloadActionResume,
        MessageKey::DownloadActionRetryFailed,
        MessageKey::DownloadFilterAll,
        MessageKey::DownloadFilterActive,
        MessageKey::DownloadFilterCompleted,
        MessageKey::DownloadFilterFailed,
        MessageKey::DownloadsEmptyAllTitle,
        MessageKey::DownloadsEmptyAllDescription,
        MessageKey::DownloadsEmptyActiveTitle,
        MessageKey::DownloadsEmptyActiveDescription,
        MessageKey::DownloadsEmptyCompletedTitle,
        MessageKey::DownloadsEmptyCompletedDescription,
        MessageKey::DownloadsEmptyFailedTitle,
        MessageKey::DownloadsEmptyFailedDescription,
        MessageKey::DownloadsPageTitle,
        MessageKey::DownloadsActionFailed,
        MessageKey::DownloadsLoadingAria,
        MessageKey::DownloadsEmptySectionAria,
        MessageKey::DownloadsTabsAria,
        MessageKey::DownloadsShowAll,
        MessageKey::CancelDialogTitle,
        MessageKey::CancelDialogDescription,
        MessageKey::CancelDialogKeep,
        MessageKey::CancelDialogConfirm,
        MessageKey::GroupCancelDialogTitle,
        MessageKey::GroupCancelDialogDescription,
        MessageKey::GroupCancelConfirm,
        MessageKey::GroupPlaylistProgress,
        MessageKey::GroupCountersAria,
        MessageKey::GroupCounterRunning,
        MessageKey::GroupCounterQueued,
        MessageKey::GroupCounterPaused,
        MessageKey::GroupCounterCompleted,
        MessageKey::GroupCounterFailed,
        MessageKey::GroupCounterCanceled,
        MessageKey::GroupCounterSkipped,
        MessageKey::GroupSummaryLoading,
        MessageKey::GroupRetrySummary,
        MessageKey::GroupRetryLimitNote,
        MessageKey::GroupEmptyEntries,
        MessageKey::GroupEntryProgress,
        MessageKey::GroupNotePaused,
        MessageKey::GroupNoteCompleted,
        MessageKey::GroupEntryRetryLimit,
        MessageKey::LibraryPageTitle,
        MessageKey::LibraryPageDescription,
        MessageKey::LibraryDeleteModalTitle,
        MessageKey::LibraryActionErrorTitle,
        MessageKey::LibraryRefreshErrorTitle,
        MessageKey::LibraryDismissNoticeAria,
        MessageKey::LibraryLoadingAria,
        MessageKey::LibraryControlsAria,
        MessageKey::LibrarySearchFilterAria,
        MessageKey::LibrarySearchLabel,
        MessageKey::LibrarySearchPlaceholder,
        MessageKey::LibraryClearSearchAria,
        MessageKey::LibraryAllPlaylists,
        MessageKey::LibraryClearFilters,
        MessageKey::LibraryRefreshAria,
        MessageKey::LibraryRefreshLabel,
        MessageKey::LibraryRefreshing,
        MessageKey::LibraryLiveUnavailable,
        MessageKey::LibraryLocalPlayerAria,
        MessageKey::LibraryEmptyTitle,
        MessageKey::LibraryEmptyDescription,
        MessageKey::LibraryNoMatchesTitle,
        MessageKey::LibraryNoMatchesDescription,
        MessageKey::LibraryItemsAria,
        MessageKey::LibrarySizeLabel,
        MessageKey::LibraryDownloadedLabel,
        MessageKey::LibraryMissingNote,
        MessageKey::LibraryOpenFolder,
        MessageKey::LibraryPlay,
        MessageKey::LibraryDelete,
        MessageKey::LibraryRemove,
        MessageKey::LibraryStatusAvailable,
        MessageKey::LibraryStatusMissing,
        MessageKey::LibraryDeleteMissingTitle,
        MessageKey::LibraryDeleteTitle,
        MessageKey::LibraryDeleteMissingDescription,
        MessageKey::LibraryDeleteDescription,
        MessageKey::LibraryDeleteMissingConfirm,
        MessageKey::LibraryDeleteConfirm,
        MessageKey::LibraryDeleteTargetLabel,
        MessageKey::LibraryDeleteWorking,
        MessageKey::MonthJan,
        MessageKey::MonthFeb,
        MessageKey::MonthMar,
        MessageKey::MonthApr,
        MessageKey::MonthMay,
        MessageKey::MonthJun,
        MessageKey::MonthJul,
        MessageKey::MonthAug,
        MessageKey::MonthSep,
        MessageKey::MonthOct,
        MessageKey::MonthNov,
        MessageKey::MonthDec,
        MessageKey::LocalPlayerBack,
        MessageKey::LocalPlayerEyebrow,
        MessageKey::LocalPlayerLoadingItem,
        MessageKey::LocalPlayerClose,
        MessageKey::LocalPlayerLoadingAria,
        MessageKey::LocalPlayerLoadingDetails,
        MessageKey::LocalPlayerMissingFileTitle,
        MessageKey::LocalPlayerMissingFileMessage,
        MessageKey::LocalPlayerNotFoundTitle,
        MessageKey::LocalPlayerNotFoundMessage,
        MessageKey::LocalPlayerInvalidIdTitle,
        MessageKey::LocalPlayerInvalidIdMessage,
        MessageKey::LocalPlayerMediaErrorTitle,
        MessageKey::LocalPlayerMediaErrorMessage,
        MessageKey::LocalPlayerLibraryErrorTitle,
        MessageKey::LocalPlayerLibraryErrorMessage,
        MessageKey::LocalPlayerMediaErrorInterrupted,
        MessageKey::LocalPlayerMediaErrorRead,
        MessageKey::LocalPlayerMediaErrorDamaged,
        MessageKey::LocalPlayerMediaErrorUnsupported,
        MessageKey::LocalPlayerMediaErrorGeneric,
        MessageKey::LocalPlayerItemDetailsAria,
        MessageKey::LocalPlayerLoadingVideo,
        MessageKey::LocalPlayerLoadingVideoText,
        MessageKey::LocalPlayerControlsAria,
        MessageKey::LocalPlayerMute,
        MessageKey::LocalPlayerUnmute,
        MessageKey::LocalPlayerSeek,
        MessageKey::LocalPlayerPlaybackTimeAria,
        MessageKey::LocalPlayerVolume,
        MessageKey::LocalPlayerFullscreen,
        MessageKey::LocalPlayerExitFullscreen,
        MessageKey::LocalPlayerPlayRejected,
        MessageKey::LocalPlayerBuffering,
        MessageKey::SettingsErrorConcurrency,
        MessageKey::SettingsErrorPathControl,
        MessageKey::SettingsErrorPathWhitespace,
        MessageKey::SettingsErrorPathAbsolute,
        MessageKey::SettingsErrorPathRoot,
        MessageKey::SettingsEngineWarningInvalidCustomPath,
        MessageKey::SettingsEngineWarningVersionProbeFailed,
        MessageKey::SettingsEngineWarningVersionUnrecognized,
        MessageKey::SettingsEngineWarningYtDlpVersionOld,
        MessageKey::SettingsEngineWarningUnknown,
        MessageKey::SettingsEngineSetupGuidance,
        MessageKey::SettingsEngineStatusSavedPathsNote,
        MessageKey::SettingsYtDlpAvailableGuidance,
        MessageKey::SettingsYtDlpMissingGuidance,
        MessageKey::SettingsYtDlpNotExecutableGuidance,
        MessageKey::SettingsFfmpegAvailableGuidance,
        MessageKey::SettingsFfmpegMissingGuidance,
        MessageKey::SettingsFfmpegNotExecutableGuidance,
        MessageKey::SettingsEngineStateAvailable,
        MessageKey::SettingsEngineStateMissing,
        MessageKey::SettingsEngineStateNotExecutable,
        MessageKey::SettingsDefaultDownloadDirLabel,
        MessageKey::SettingsAutoDetectEngineLabel,
        MessageKey::SettingsQualityNoteBest,
        MessageKey::SettingsQualityNote1080,
        MessageKey::SettingsQualityNote720,
        MessageKey::SettingsQualityNote480,
        MessageKey::SettingsQualityNote360,
        MessageKey::SettingsQualityNoteAudio,
        MessageKey::SettingsLoadErrorTitle,
        MessageKey::SettingsSaveErrorTitle,
        MessageKey::SettingsPickerErrorTitle,
        MessageKey::SettingsEngineStatusErrorTitle,
        MessageKey::SettingsEngineRefreshErrorTitle,
        MessageKey::SettingsSavedNotice,
        MessageKey::SettingsSavedEngineNotice,
        MessageKey::SettingsThemeNoteSystem,
        MessageKey::SettingsThemeNoteLight,
        MessageKey::SettingsThemeNoteDark,
        MessageKey::SettingsPageDescription,
        MessageKey::SettingsGeneralTitle,
        MessageKey::SettingsGeneralDescription,
        MessageKey::SettingsAppearanceLanguageLegend,
        MessageKey::SettingsLanguageLabel,
        MessageKey::SettingsLanguageEnglishNote,
        MessageKey::SettingsLanguageArabicNote,
        MessageKey::SettingsLanguageHint,
        MessageKey::SettingsThemeLabel,
        MessageKey::SettingsThemeHint,
        MessageKey::SettingsDownloadsSectionDescription,
        MessageKey::SettingsDownloadPreferencesLegend,
        MessageKey::SettingsDownloadFolderLabel,
        MessageKey::SettingsDownloadFolderPlaceholder,
        MessageKey::SettingsChooseFolder,
        MessageKey::SettingsResetDefault,
        MessageKey::SettingsDownloadFolderHint,
        MessageKey::SettingsSavedPrefix,
        MessageKey::SettingsDefaultQualityLabel,
        MessageKey::SettingsDefaultQualityHint,
        MessageKey::SettingsConcurrencyLabel,
        MessageKey::SettingsConcurrencyHint,
        MessageKey::SettingsNotificationsLabel,
        MessageKey::SettingsNotificationsHint,
        MessageKey::SettingsEnginesTitle,
        MessageKey::SettingsEnginesDescription,
        MessageKey::SettingsEnginePathsLegend,
        MessageKey::SettingsYtDlpPathLabel,
        MessageKey::SettingsYtDlpPlaceholder,
        MessageKey::SettingsChooseFile,
        MessageKey::SettingsClear,
        MessageKey::SettingsYtDlpHint,
        MessageKey::SettingsFfmpegPathLabel,
        MessageKey::SettingsFfmpegPlaceholder,
        MessageKey::SettingsFfmpegHint,
        MessageKey::SettingsEngineStatusTitle,
        MessageKey::SettingsRefreshEngines,
        MessageKey::SettingsEngineVersionPrefix,
        MessageKey::SettingsRefreshingEngineStatus,
        MessageKey::SettingsCheckingEngineStatus,
        MessageKey::SettingsEngineUnavailable,
        MessageKey::SettingsUnsavedChanges,
        MessageKey::SettingsDiscardChanges,
        MessageKey::SettingsSaveChanges,
        MessageKey::PlayerStateUnstarted,
        MessageKey::PlayerStateEnded,
        MessageKey::PlayerStatePlaying,
        MessageKey::PlayerStatePaused,
        MessageKey::PlayerStateBuffering,
        MessageKey::PlayerStateVideoCued,
        MessageKey::PlayerStateUnknown,
        MessageKey::PlayerConnectionIdle,
        MessageKey::PlayerConnectionLoadingEmbed,
        MessageKey::PlayerConnectionListening,
        MessageKey::PlayerConnectionConnected,
        MessageKey::PlayerConnectionTimedOut,
        MessageKey::PlayerErrorInvalidVideoIdTitle,
        MessageKey::PlayerErrorInvalidVideoIdGuidance,
        MessageKey::PlayerErrorInvalidRequestTitle,
        MessageKey::PlayerErrorInvalidRequestGuidance,
        MessageKey::PlayerErrorHtml5PlayerTitle,
        MessageKey::PlayerErrorHtml5PlayerGuidance,
        MessageKey::PlayerErrorVideoNotFoundTitle,
        MessageKey::PlayerErrorVideoNotFoundGuidance,
        MessageKey::PlayerErrorEmbeddingDisabledTitle,
        MessageKey::PlayerErrorEmbeddingDisabledGuidance,
        MessageKey::PlayerErrorOriginConfigurationTitle,
        MessageKey::PlayerErrorOriginConfigurationGuidance,
        MessageKey::PlayerErrorConnectionTimeoutTitle,
        MessageKey::PlayerErrorConnectionTimeoutGuidance,
        MessageKey::PlayerErrorBridgeUnavailableTitle,
        MessageKey::PlayerErrorBridgeUnavailableGuidance,
        MessageKey::PlayerErrorUnknownTitle,
        MessageKey::PlayerErrorUnknownGuidance,
        MessageKey::PlayerSectionAria,
        MessageKey::PlayerControlsAria,
        MessageKey::PlayerVolumeLevelAria,
        MessageKey::DownloadDialogTitle,
        MessageKey::DownloadDialogDescription,
        MessageKey::ExistingFilesNote,
        MessageKey::ExistingDownloadsLookupErrorNote,
        MessageKey::SettingsFallbackNote,
        MessageKey::DownloadStartedTitle,
        MessageKey::QualityHeading,
        MessageKey::DownloadDialogNotReady,
        MessageKey::DownloadDialogVideoEyebrow,
        MessageKey::DownloadDialogDestinationHeading,
        MessageKey::DownloadDialogFolderLabel,
        MessageKey::DownloadDialogFileNameLabel,
        MessageKey::DownloadDialogUnavailable,
        MessageKey::DownloadDialogCheckingExisting,
        MessageKey::DownloadDialogBlockedNote,
        MessageKey::DuplicateActiveRunning,
        MessageKey::DuplicateActiveQueued,
        MessageKey::DuplicateActivePaused,
        MessageKey::DuplicateActiveGeneric,
        MessageKey::DuplicateCompleted,
        MessageKey::DownloadStartQueuedMessage,
        MessageKey::DownloadStartRunningMessage,
        MessageKey::DownloadStartCompletedMessage,
        MessageKey::DownloadStartPausedMessage,
        MessageKey::DownloadStartFailedMessage,
        MessageKey::DownloadStartCanceledMessage,
        MessageKey::PlaylistStartDialogTitle,
        MessageKey::PlaylistStartDialogDescription,
        MessageKey::PlaylistPreviewLoading,
        MessageKey::PlaylistAllSkippedNote,
        MessageKey::PlaylistStartedTitle,
        MessageKey::SkipUnavailable,
        MessageKey::SkipLiveStream,
        MessageKey::SkipMissingVideoId,
        MessageKey::SkipDuplicateInPlaylist,
        MessageKey::SkipAlreadyInLibrary,
        MessageKey::SkipActiveDownload,
        MessageKey::SkipCompletedDownload,
        MessageKey::SkipUnavailableDeleted,
        MessageKey::SkipUnavailablePrivate,
        MessageKey::SkipUnavailableMissingId,
        MessageKey::SkipUnavailableGeneric,
        MessageKey::SkipNoValidVideoId,
        MessageKey::SkipDuplicateGeneric,
        MessageKey::SkipAlreadySavedLibrary,
        MessageKey::SkipActiveDownloadDetail,
        MessageKey::SkipCompletedDetail,
        MessageKey::PlaylistScopeAll,
        MessageKey::PlaylistDialogNotReady,
        MessageKey::PlaylistPreviewHeading,
        MessageKey::PlaylistPreviewRetry,
        MessageKey::PlaylistPreviewFolderFallback,
        MessageKey::PlaylistPreviewWillDownload,
        MessageKey::PlaylistPreviewWillSkip,
        MessageKey::PlaylistPreviewSelected,
        MessageKey::PlaylistPreviewSkippedReasons,
        MessageKey::PlaylistPreviewSkippedEntries,
        MessageKey::PlaylistPreviewPlaylistFolder,
        MessageKey::NotificationRegionAria,
        MessageKey::NotificationStartedTitle,
        MessageKey::NotificationCompletedTitle,
        MessageKey::NotificationFailedTitle,
        MessageKey::NotificationPlaylistStartedTitle,
        MessageKey::NotificationPlaylistCompletedTitle,
        MessageKey::NotificationPlaylistPartialTitle,
        MessageKey::NotificationPlaylistFailedTitle,
        MessageKey::NotificationOpenLibrary,
        MessageKey::NotificationSystemDownloadCompletedTitle,
        MessageKey::NotificationSystemDownloadFailedTitle,
        MessageKey::NotificationSystemPlaylistCompletedTitle,
        MessageKey::NotificationSystemPlaylistPartialTitle,
        MessageKey::NotificationSystemPlaylistFailedTitle,
        MessageKey::AboutAppSectionTitle,
        MessageKey::AboutAppDescription,
        MessageKey::AboutAppVersionLabel,
        MessageKey::AboutAppIdentifierLabel,
        MessageKey::AboutLicenseLabel,
        MessageKey::AboutLicenseValue,
        MessageKey::AboutEnginesSectionTitle,
        MessageKey::AboutEnginesSectionDescription,
        MessageKey::AboutSystemSectionTitle,
        MessageKey::AboutSystemOsLabel,
        MessageKey::AboutSystemOsVersionLabel,
        MessageKey::AboutSystemArchitectureLabel,
        MessageKey::AboutSystemWebViewLabel,
        MessageKey::AboutSystemUnknown,
        MessageKey::AboutDiagnosticsSectionTitle,
        MessageKey::AboutDiagnosticsSectionDescription,
        MessageKey::AboutDiagnosticsLoading,
        MessageKey::AboutDiagnosticsLoadErrorTitle,
        MessageKey::AboutCopyDiagnostics,
        MessageKey::AboutDiagnosticsCopied,
        MessageKey::AboutDiagnosticsCopyFailed,
        MessageKey::AboutOpenLogsFolder,
        MessageKey::AboutLogsFolderOpened,
        MessageKey::AboutLogsFolderFailedTitle,
        MessageKey::AboutDiagnosticsReportLabel,
        MessageKey::AboutDiagnosticsReportHint,
        MessageKey::AboutDiagnosticsPrivacyNote,
        MessageKey::AboutShortcutsSectionTitle,
        MessageKey::AboutShortcutsSectionDescription,
        MessageKey::AboutShortcutScopeLabel,
        MessageKey::AboutShortcutScopeWatch,
        MessageKey::AboutShortcutScopeLibrary,
        MessageKey::AboutShortcutScopeBoth,
        MessageKey::AboutShortcutKeySpace,
        MessageKey::AboutShortcutKeyArrowLeft,
        MessageKey::AboutShortcutKeyArrowRight,
        MessageKey::AboutShortcutKeyM,
        MessageKey::AboutShortcutPlayPauseTitle,
        MessageKey::AboutShortcutPlayPauseDescription,
        MessageKey::AboutShortcutSeekBackTitle,
        MessageKey::AboutShortcutSeekBackDescription,
        MessageKey::AboutShortcutSeekForwardTitle,
        MessageKey::AboutShortcutSeekForwardDescription,
        MessageKey::AboutShortcutMuteTitle,
        MessageKey::AboutShortcutMuteDescription,
        MessageKey::AboutDocsSectionTitle,
        MessageKey::AboutDocsSectionDescription,
        MessageKey::AboutDocUserGuide,
        MessageKey::AboutDocUserGuideDescription,
        MessageKey::AboutDocUsagePolicy,
        MessageKey::AboutDocUsagePolicyDescription,
        MessageKey::AboutDocThirdPartyLicenses,
        MessageKey::AboutDocThirdPartyLicensesDescription,
        MessageKey::AboutDocEngineSetup,
        MessageKey::AboutDocEngineSetupDescription,
        MessageKey::AboutDocKeyboardShortcuts,
        MessageKey::AboutDocKeyboardShortcutsDescription,
        MessageKey::AboutDocOpening,
        MessageKey::AboutDocOpened,
        MessageKey::AboutDocUnavailable,
        MessageKey::AboutDocOpenFailedTitle,
        MessageKey::AboutUpdateSectionTitle,
        MessageKey::AboutUpdateSectionDescription,
        MessageKey::AboutUpdatePrivacyNote,
        MessageKey::AboutUpdateCurrentVersionLabel,
        MessageKey::AboutUpdateAvailableVersionLabel,
        MessageKey::AboutUpdateInstalledVersionLabel,
        MessageKey::AboutUpdatePublishedLabel,
        MessageKey::AboutUpdateCheckButton,
        MessageKey::AboutUpdateChecking,
        MessageKey::AboutUpdateIdle,
        MessageKey::AboutUpdateUpToDate,
        MessageKey::AboutUpdateAvailableTitle,
        MessageKey::AboutUpdateReleaseNotesLabel,
        MessageKey::AboutUpdateNoNotes,
        MessageKey::AboutUpdateDownloadInstall,
        MessageKey::AboutUpdateInstalling,
        MessageKey::AboutUpdateInstalledTitle,
        MessageKey::AboutUpdateInstalledNote,
        MessageKey::AboutUpdateDialogTitle,
        MessageKey::AboutUpdateDialogDescription,
        MessageKey::AboutUpdateDialogConfirm,
        MessageKey::AboutUpdateErrorCheckTitle,
        MessageKey::AboutUpdateErrorNetworkCheck,
        MessageKey::AboutUpdateErrorCheckGeneric,
        MessageKey::AboutUpdateErrorInstallTitle,
        MessageKey::AboutUpdateErrorNetworkInstall,
        MessageKey::AboutUpdateErrorChanged,
        MessageKey::AboutUpdateErrorInstallGeneric,
        MessageKey::SettingsYouTubeAccountTitle,
        MessageKey::SettingsYouTubeAccountDescription,
        MessageKey::SettingsYouTubeAccountConnected,
        MessageKey::SettingsYouTubeAccountDisconnected,
        MessageKey::SettingsYouTubeAccountLoading,
        MessageKey::SettingsYouTubeAccountConnectedNote,
        MessageKey::SettingsYouTubeAccountDisconnectedNote,
        MessageKey::SettingsYouTubeAccountSignIn,
        MessageKey::SettingsYouTubeAccountDisconnect,
        MessageKey::SettingsYouTubeAccountOpened,
        MessageKey::SettingsYouTubeAccountNotCompleted,
        MessageKey::SettingsYouTubeAccountConnectedNotice,
        MessageKey::SettingsYouTubeAccountDisconnectedNotice,
        MessageKey::SettingsYouTubeAccountActionErrorTitle,
        MessageKey::SettingsYouTubeAccountPrivacyNote,
        MessageKey::WatchPrivateSignInHint,
        MessageKey::WatchPrivateAccessNote,
        MessageKey::WatchPrivateSignInAction,
        MessageKey::WatchPrivateSignInConnected,
        MessageKey::WatchPrivateSignInPending,
        MessageKey::WatchPrivateAccountErrorTitle,
    ];
}

/// Translates a message key for the requested language.
pub const fn t(language: Language, key: MessageKey) -> &'static str {
    match language {
        Language::En => en::text(key),
        Language::Ar => ar::text(key),
    }
}

/// Reactive language signal from the shared settings store (or English when
/// rendered outside a mounted app).
pub fn use_language() -> Signal<Language> {
    crate::state::settings::language_signal()
}

/// Convenience reactive string signal for one dictionary key.
///
/// Must be called inside a reactive component body (it reads the settings
/// context). Views that already hold a language signal can instead use
/// `move || t(language.get(), key)`.
pub fn t_signal(key: MessageKey) -> Signal<String> {
    let language = use_language();
    Signal::derive(move || t(language.get(), key).to_string())
}

/// Complete localized error copy derived from the stable shared keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorCopy {
    /// Stable snake_case message key (`ErrorCode::message_key`).
    pub message_key: &'static str,
    /// Stable snake_case suggested-action key
    /// (`ErrorCode::suggested_action_key`).
    pub suggested_action_key: &'static str,
    /// Localized user-facing message.
    pub message: &'static str,
    /// Localized suggested next action.
    pub action: &'static str,
    /// Whether retrying the same operation may be useful.
    pub retryable: bool,
}

const fn error_message_variant(code: ErrorCode) -> MessageKey {
    match code {
        ErrorCode::InvalidInput => MessageKey::ErrInvalidInput,
        ErrorCode::InvalidUrl => MessageKey::ErrInvalidUrl,
        ErrorCode::NotFound => MessageKey::ErrNotFound,
        ErrorCode::VideoUnavailable => MessageKey::ErrVideoUnavailable,
        ErrorCode::VideoPrivate => MessageKey::ErrVideoPrivate,
        ErrorCode::VideoDeleted => MessageKey::ErrVideoDeleted,
        ErrorCode::GeoBlocked => MessageKey::ErrGeoBlocked,
        ErrorCode::LiveUnsupported => MessageKey::ErrLiveUnsupported,
        ErrorCode::PlaylistEmpty => MessageKey::ErrPlaylistEmpty,
        ErrorCode::PlaylistUnavailable => MessageKey::ErrPlaylistUnavailable,
        ErrorCode::Network => MessageKey::ErrNetwork,
        ErrorCode::EngineTimeout => MessageKey::ErrEngineTimeout,
        ErrorCode::Canceled => MessageKey::ErrCanceled,
        ErrorCode::EngineNotInstalled => MessageKey::ErrEngineNotInstalled,
        ErrorCode::FfmpegNotInstalled => MessageKey::ErrFfmpegNotInstalled,
        ErrorCode::EngineNotExecutable => MessageKey::ErrEngineNotExecutable,
        ErrorCode::EngineProcessFailed => MessageKey::ErrEngineProcessFailed,
        ErrorCode::EngineParseError => MessageKey::ErrEngineParseError,
        ErrorCode::EngineIoError => MessageKey::ErrEngineIoError,
        ErrorCode::YoutubeSignInRequired => MessageKey::ErrYoutubeSignInRequired,
        ErrorCode::DiskFull => MessageKey::ErrDiskFull,
        ErrorCode::PermissionDenied => MessageKey::ErrPermissionDenied,
        ErrorCode::FileExists => MessageKey::ErrFileExists,
        ErrorCode::PathOutsideRoot => MessageKey::ErrPathOutsideRoot,
        ErrorCode::DuplicateDownload => MessageKey::ErrDuplicateDownload,
        ErrorCode::InvalidStateTransition => MessageKey::ErrInvalidStateTransition,
        ErrorCode::DatabaseError => MessageKey::ErrDatabaseError,
        ErrorCode::SettingsInvalid => MessageKey::ErrSettingsInvalid,
        ErrorCode::Internal => MessageKey::ErrInternal,
    }
}

const fn error_action_variant(code: ErrorCode) -> MessageKey {
    match code {
        ErrorCode::InvalidInput
        | ErrorCode::InvalidUrl
        | ErrorCode::PathOutsideRoot
        | ErrorCode::SettingsInvalid => MessageKey::ActionFixInput,
        ErrorCode::NotFound | ErrorCode::InvalidStateTransition => MessageKey::ActionRefresh,
        ErrorCode::VideoUnavailable
        | ErrorCode::VideoPrivate
        | ErrorCode::VideoDeleted
        | ErrorCode::GeoBlocked
        | ErrorCode::PlaylistEmpty
        | ErrorCode::PlaylistUnavailable => MessageKey::ActionTryAnotherVideo,
        ErrorCode::LiveUnsupported => MessageKey::ActionWaitForCompletion,
        ErrorCode::Network => MessageKey::ActionCheckConnection,
        ErrorCode::EngineTimeout
        | ErrorCode::Canceled
        | ErrorCode::EngineProcessFailed
        | ErrorCode::EngineParseError
        | ErrorCode::EngineIoError
        | ErrorCode::DatabaseError
        | ErrorCode::Internal => MessageKey::ActionRetry,
        ErrorCode::EngineNotInstalled
        | ErrorCode::FfmpegNotInstalled
        | ErrorCode::EngineNotExecutable => MessageKey::ActionOpenSettings,
        ErrorCode::YoutubeSignInRequired => MessageKey::ActionTryLater,
        ErrorCode::DiskFull => MessageKey::ActionFreeSpace,
        ErrorCode::PermissionDenied => MessageKey::ActionCheckPermissions,
        ErrorCode::FileExists => MessageKey::ActionChangeDestination,
        ErrorCode::DuplicateDownload => MessageKey::ActionOpenDownloads,
    }
}

/// Stable message key for an error code.
pub const fn error_message_key(code: ErrorCode) -> &'static str {
    code.message_key()
}

/// Stable suggested-action key for an error code.
pub const fn error_action_key(code: ErrorCode) -> &'static str {
    code.suggested_action_key()
}

/// Whether retrying the operation may be useful for this code (shared
/// metadata mirrored from the core contract).
pub const fn error_retryable(code: ErrorCode) -> bool {
    code.is_retryable()
}

/// Localized user-facing message for a shared error code.
///
/// Every `ErrorCode` has clear English and Arabic copy. Restricted/private
/// content messages state that the content is unsupported and never attempt a
/// bypass; the paired suggested action tells the user to choose public
/// content instead.
pub const fn error_message(code: ErrorCode, language: Language) -> &'static str {
    t(language, error_message_variant(code))
}

/// Localized suggested next action for a shared error code.
pub const fn error_action(code: ErrorCode, language: Language) -> &'static str {
    t(language, error_action_variant(code))
}

/// Full localized copy for an error code.
pub const fn error_copy(code: ErrorCode, language: Language) -> ErrorCopy {
    ErrorCopy {
        message_key: code.message_key(),
        suggested_action_key: code.suggested_action_key(),
        message: error_message(code, language),
        action: error_action(code, language),
        retryable: code.is_retryable(),
    }
}

/// Resolves a stable message key back to its error code (for tolerant
/// rendering helpers and tests).
pub fn error_code_from_message_key(key: &str) -> Option<ErrorCode> {
    ErrorCode::ALL
        .into_iter()
        .find(|code| code.message_key() == key)
}

/// Translates a stable message key for the requested language.
///
/// Unknown/malformed keys fall back to the generic internal-error message so
/// the UI never shows a blank error or crashes.
pub fn translate_message_key(key: &str, language: Language) -> &'static str {
    match error_code_from_message_key(key) {
        Some(code) => error_message(code, language),
        None => error_message(ErrorCode::Internal, language),
    }
}

/// Translates a stable suggested-action key for the requested language.
///
/// Unknown keys fall back to the generic retry action.
pub fn translate_action_key(key: &str, language: Language) -> &'static str {
    match ErrorCode::ALL
        .into_iter()
        .find(|code| code.suggested_action_key() == key)
    {
        Some(code) => error_action(code, language),
        None => error_action(ErrorCode::Internal, language),
    }
}

/// Fallback message for a failed operation that has no stable error code.
pub const fn generic_failure_message(language: Language) -> &'static str {
    t(language, MessageKey::DownloadFailedGeneric)
}

/// Combined localized message + suggested action used by compact error
/// displays (shared error banner, dialog guidance fallback).
pub fn error_summary(code: ErrorCode, language: Language) -> String {
    format!(
        "{} {}",
        error_message(code, language),
        error_action(code, language)
    )
}

/// Localized byte-size formatting using binary units (T-602).
///
/// Digits stay Western/locale-neutral for deterministic formatting and RTL
/// safety; the unit labels are localized (`B`/`KB`/`MB`/`GB` and
/// `بايت`/`ك.ب`/`م.ب`/`ج.ب`). Values below 1024 stay whole bytes; larger values
/// use one decimal place.
pub fn format_bytes(language: Language, bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * 1024 * 1024;
    if bytes < KIB {
        format!("{bytes} {}", t(language, MessageKey::UnitByte))
    } else if bytes < MIB {
        format!(
            "{:.1} {}",
            bytes as f64 / KIB as f64,
            t(language, MessageKey::UnitKilobyte)
        )
    } else if bytes < GIB {
        format!(
            "{:.1} {}",
            bytes as f64 / MIB as f64,
            t(language, MessageKey::UnitMegabyte)
        )
    } else {
        format!(
            "{:.1} {}",
            bytes as f64 / GIB as f64,
            t(language, MessageKey::UnitGigabyte)
        )
    }
}

/// Localized transfer speed formatting (`512 B/s`, `1.0 MB/s`; Arabic uses
/// `ث` for seconds).
pub fn format_speed(language: Language, speed_bps: u64) -> String {
    format!(
        "{}/{}",
        format_bytes(language, speed_bps),
        t(language, MessageKey::UnitPerSecond)
    )
}

/// Localized estimated-time formatting (`30s`, `1m 05s`, `1h 01m`).
pub fn format_eta(language: Language, total: u64) -> String {
    let sec = t(language, MessageKey::UnitSeconds);
    let min = t(language, MessageKey::UnitMinutes);
    if total < 60 {
        format!("{total}{sec}")
    } else if total < 3600 {
        let minutes = total / 60;
        let seconds = total % 60;
        format!("{minutes}{min} {seconds:02}{sec}")
    } else {
        let hours = total / 3600;
        let minutes = (total % 3600) / 60;
        let hour = t(language, MessageKey::UnitHours);
        format!("{hours}{hour} {minutes:02}{min}")
    }
}

macro_rules! localized_str {
    ($name:ident($($arg:ident: $ty:ty),*)) => {
        pub fn $name(language: Language, $($arg: $ty),*) -> String {
            match language {
                Language::En => en::$name($($arg),*),
                Language::Ar => ar::$name($($arg),*),
            }
        }
    };
}

localized_str!(close_named(title: &str));
localized_str!(about_content_aria(title: &str));
localized_str!(about_page_placeholder(title: &str));
localized_str!(watch_named(title: &str));
localized_str!(searching_for(query: &str));
localized_str!(no_results_for(query: &str));
localized_str!(results_heading(query: &str, count: usize));
localized_str!(watch_thumbnail_alt(title: &str));
localized_str!(download_unavailable_aria(reason: &str));
localized_str!(playlist_count(total: u32));
localized_str!(truncation_notice(returned: usize, total: u32));
localized_str!(playlist_selection_summary(selected: usize, playable: usize));
localized_str!(playlist_entries_aria(title: &str));
localized_str!(playlist_select_entry_aria(index: u32, title: &str));
localized_str!(playlist_play_entry_aria(index: u32, title: &str));
localized_str!(playlist_entry_aria(index: u32));
localized_str!(download_selected_unavailable_aria(reason: &str));
localized_str!(download_all_unavailable_aria(reason: &str));
localized_str!(quality_detail_fallback(cap: u16, effective: u16));
localized_str!(quality_detail_offered(cap: u16, effective: u16));
localized_str!(quality_detail_cap(cap: u16));
localized_str!(quality_detail_best_height(effective: u16));
localized_str!(quality_detail_ffmpeg_suffix(base: &str));
localized_str!(retries_count(count: u32));
localized_str!(transferred_of(amount: &str));
localized_str!(group_total_skipped(total: u32, skipped: u32));
localized_str!(group_summary_error(title: &str, action: &str));
localized_str!(download_actions_aria(title: &str));
localized_str!(group_actions_aria(title: &str));
localized_str!(cancel_named(title: &str));
localized_str!(group_cancel_scope(active: u32));
localized_str!(toggle_entries_label(expanded: bool, total: usize));
localized_str!(show_more_label(remaining: usize));
localized_str!(download_status_line(status: &str));
localized_str!(library_count_label(total: usize, visible: usize, filtered: bool));
localized_str!(playlist_badge(id: &str, index: Option<u32>));
localized_str!(playlist_index_badge(index: u32));
localized_str!(play_aria(title: &str, missing: bool));
localized_str!(open_folder_aria(title: &str, missing: bool));
localized_str!(delete_aria(title: &str, missing: bool));
localized_str!(opened_folder_notice(title: Option<&str>));
localized_str!(opened_player_notice(title: Option<&str>));
localized_str!(removed_notice(title: &str));
localized_str!(deleted_notice(title: &str));
localized_str!(local_player_video_aria(title: &str));
localized_str!(time_of(current: &str, total: &str));
localized_str!(player_error_code(code: i64));
localized_str!(playlist_scope_selected(count: usize));
localized_str!(skip_duplicate_of_index(index: u32));
localized_str!(playlist_preview_more_skipped(remaining: usize));
localized_str!(playlist_preview_quality_line(preset_label: &str));
localized_str!(playlist_started_status(queued: u32, running: u32, skipped: u32));
localized_str!(playlist_started_message(jobs: u32, skipped: u32));
localized_str!(library_date(year: u32, month: u32, day: u32, time: Option<&str>));
localized_str!(sidebar_account_connected_since(date: &str));
localized_str!(notification_download_started_body(title: &str));
localized_str!(notification_download_completed_body(title: &str));
localized_str!(notification_download_failed_body(title: &str, reason: &str));
localized_str!(notification_playlist_started_body(title: &str));
localized_str!(notification_playlist_completed_body(
    title: &str,
    completed: u32,
    skipped: u32
));
localized_str!(notification_playlist_partial_body(
    title: &str,
    completed: u32,
    failed: u32,
    canceled: u32,
    skipped: u32
));
localized_str!(notification_playlist_failed_body(
    title: &str,
    failed: u32,
    canceled: u32,
    skipped: u32
));

/// Localized lookup-error note for the single-video dialog (safe error detail
/// only).
pub fn existing_lookup_error_note(language: Language, detail: &str) -> String {
    format!(
        "{} ({detail})",
        t(language, MessageKey::ExistingDownloadsLookupErrorNote)
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fetchly_shared::{ErrorCode, Language};

    use super::*;

    fn contains_arabic(text: &str) -> bool {
        text.chars()
            .any(|ch| ('\u{0600}'..='\u{06FF}').contains(&ch))
    }

    #[test]
    fn arabic_is_rtl_and_english_is_ltr() {
        assert_eq!(direction_for(Language::Ar), Direction::Rtl);
        assert_eq!(direction_for(Language::Ar).as_str(), "rtl");
        assert_eq!(lang_code(Language::Ar), "ar");

        assert_eq!(direction_for(Language::En), Direction::Ltr);
        assert_eq!(direction_for(Language::En).as_str(), "ltr");
        assert_eq!(lang_code(Language::En), "en");
    }

    #[test]
    fn every_dictionary_key_has_non_empty_en_and_ar_text() {
        let mut seen = BTreeSet::new();
        for &key in MessageKey::ALL {
            assert!(seen.insert(key), "duplicate key in ALL: {key:?}");
            let en = t(Language::En, key);
            let ar = t(Language::Ar, key);
            assert!(!en.trim().is_empty(), "empty EN text for {key:?}");
            assert!(!ar.trim().is_empty(), "empty AR text for {key:?}");
            // Native language names stay identical in both dictionaries.
            let untranslated = matches!(
                key,
                MessageKey::LanguageNameEnglish
                    | MessageKey::LanguageNameArabic
                    | MessageKey::QualityLabel1080
                    | MessageKey::QualityLabel720
                    | MessageKey::QualityLabel480
                    | MessageKey::QualityLabel360
            );
            if !untranslated {
                assert!(
                    !contains_arabic(en),
                    "EN text contains Arabic for {key:?}: {en}"
                );
                assert_ne!(en, ar, "untranslated key {key:?}: {en}");
                assert!(
                    contains_arabic(ar),
                    "AR text must contain Arabic for {key:?}: {ar}"
                );
            }
        }
        assert_eq!(seen.len(), MessageKey::ALL.len());
        // 29 stable ErrorCode messages + 12 shared action keys + feature keys.
        assert!(MessageKey::ALL.len() > 400, "dictionary unexpectedly small");
    }

    #[test]
    fn every_error_code_has_en_and_ar_message_and_action() {
        let mut message_keys = BTreeSet::new();
        let mut action_keys = BTreeSet::new();
        assert_eq!(ErrorCode::ALL.len(), 29);

        for code in ErrorCode::ALL {
            let en_message = error_message(code, Language::En);
            let ar_message = error_message(code, Language::Ar);
            let en_action = error_action(code, Language::En);
            let ar_action = error_action(code, Language::Ar);

            assert!(!en_message.trim().is_empty(), "EN message {code:?}");
            assert!(!ar_message.trim().is_empty(), "AR message {code:?}");
            assert!(!en_action.trim().is_empty(), "EN action {code:?}");
            assert!(!ar_action.trim().is_empty(), "AR action {code:?}");
            assert_ne!(
                en_message, ar_message,
                "message must be translated {code:?}"
            );
            assert_ne!(en_action, ar_action, "action must be translated {code:?}");
            assert!(
                contains_arabic(ar_message),
                "AR message must be Arabic {code:?}: {ar_message}"
            );
            assert!(
                contains_arabic(ar_action),
                "AR action must be Arabic {code:?}: {ar_action}"
            );
            assert!(!contains_arabic(en_message), "EN message {code:?}");
            assert!(!contains_arabic(en_action), "EN action {code:?}");

            assert_eq!(error_message_key(code), code.message_key());
            assert_eq!(error_action_key(code), code.suggested_action_key());
            assert_eq!(error_retryable(code), code.is_retryable());
            assert_eq!(
                error_copy(code, Language::Ar),
                ErrorCopy {
                    message_key: code.message_key(),
                    suggested_action_key: code.suggested_action_key(),
                    message: ar_message,
                    action: ar_action,
                    retryable: code.is_retryable(),
                }
            );

            assert!(
                message_keys.insert(code.message_key()),
                "duplicate {code:?}"
            );
            action_keys.insert(code.suggested_action_key());
        }
        assert_eq!(message_keys.len(), 29);
        assert_eq!(action_keys.len(), 12);
    }

    #[test]
    fn key_translation_helpers_cover_every_stable_key_and_fallback_safely() {
        for code in ErrorCode::ALL {
            for language in [Language::En, Language::Ar] {
                assert_eq!(
                    translate_message_key(code.message_key(), language),
                    error_message(code, language),
                    "message key {} {language:?}",
                    code.message_key()
                );
                assert_eq!(
                    translate_action_key(code.suggested_action_key(), language),
                    error_action(code, language),
                    "action key {} {language:?}",
                    code.suggested_action_key()
                );
            }
            assert_eq!(error_code_from_message_key(code.message_key()), Some(code));
        }

        for key in ["", "unknown_key", "action_unknown", "not a key"] {
            for language in [Language::En, Language::Ar] {
                let message = translate_message_key(key, language);
                let action = translate_action_key(key, language);
                assert!(!message.trim().is_empty(), "fallback message {key:?}");
                assert!(!action.trim().is_empty(), "fallback action {key:?}");
            }
            assert_eq!(
                translate_message_key(key, Language::En),
                error_message(ErrorCode::Internal, Language::En)
            );
            assert_eq!(
                translate_action_key(key, Language::En),
                error_action(ErrorCode::Internal, Language::En)
            );
        }
    }

    #[test]
    fn restricted_content_copy_states_no_bypass_and_retry_metadata_is_exposed() {
        for code in [
            ErrorCode::VideoUnavailable,
            ErrorCode::VideoPrivate,
            ErrorCode::VideoDeleted,
            ErrorCode::GeoBlocked,
            ErrorCode::PlaylistUnavailable,
            ErrorCode::YoutubeSignInRequired,
        ] {
            let action = error_action(code, Language::En);
            assert!(
                action.contains("doesn't support") || action.contains("isn't supported"),
                "restricted action must state unsupported/bypass policy: {action}"
            );
            assert!(
                action.contains("restrictions") || action.contains("signing in"),
                "restricted action must mention restrictions/sign-in: {action}"
            );
            let arabic = error_action(code, Language::Ar);
            assert!(
                arabic.contains("القيود") || arabic.contains("تسجيل الدخول"),
                "Arabic restricted action must mention restrictions/sign-in: {arabic}"
            );
            assert!(!error_retryable(code));
        }
        assert!(error_retryable(ErrorCode::Network));
        assert!(error_retryable(ErrorCode::EngineTimeout));
        assert!(error_retryable(ErrorCode::Internal));
        assert!(!error_retryable(ErrorCode::DiskFull));
        assert!(!error_retryable(ErrorCode::EngineNotInstalled));

        for code in ErrorCode::ALL {
            for language in [Language::En, Language::Ar] {
                let summary = error_summary(code, language);
                assert!(summary.contains(error_message(code, language)));
                assert!(summary.contains(error_action(code, language)));
            }
        }
    }

    #[test]
    fn locale_aware_size_speed_and_eta_formatting_is_localized() {
        assert_eq!(format_bytes(Language::En, 0), "0 B");
        assert_eq!(format_bytes(Language::En, 512), "512 B");
        assert_eq!(format_bytes(Language::En, 1024), "1.0 KB");
        assert_eq!(format_bytes(Language::En, 1_048_576), "1.0 MB");
        assert_eq!(format_bytes(Language::En, 1_073_741_824), "1.0 GB");
        assert_eq!(format_bytes(Language::Ar, 0), "0 بايت");
        assert_eq!(format_bytes(Language::Ar, 1536), "1.5 ك.ب");
        assert_eq!(format_bytes(Language::Ar, 1_048_576), "1.0 م.ب");
        assert_eq!(format_bytes(Language::Ar, 1_073_741_824), "1.0 ج.ب");
        assert!(!format_bytes(Language::Ar, 1536).contains(','));

        assert_eq!(format_speed(Language::En, 512), "512 B/s");
        assert_eq!(format_speed(Language::Ar, 512), "512 بايت/ث");
        assert_eq!(format_eta(Language::En, 0), "0s");
        assert_eq!(format_eta(Language::En, 65), "1m 05s");
        assert_eq!(format_eta(Language::En, 3661), "1h 01m");
        assert_eq!(format_eta(Language::Ar, 30), "30ث");
        assert_eq!(format_eta(Language::Ar, 65), "1د 05ث");
        assert_eq!(format_eta(Language::Ar, 3661), "1س 01د");
    }

    #[test]
    fn localized_format_helpers_translate_every_language() {
        for language in [Language::En, Language::Ar] {
            assert!(!close_named(language, "Item").is_empty());
            assert!(!watch_named(language, "Title").is_empty());
            assert!(!searching_for(language, "cats").is_empty());
            assert!(!no_results_for(language, "cats").is_empty());
            assert!(!results_heading(language, "cats", 1).is_empty());
            assert!(!results_heading(language, "cats", 3).is_empty());
            assert!(!watch_thumbnail_alt(language, "Title").is_empty());
            assert!(!playlist_count(language, 1).is_empty());
            assert!(!playlist_count(language, 4).is_empty());
            assert!(!truncation_notice(language, 2, 1005).is_empty());
            assert!(!playlist_badge(language, "PL1", Some(2)).is_empty());
            assert!(!playlist_badge(language, "PL1", None).is_empty());
            assert!(!play_aria(language, "T", false).is_empty());
            assert!(!play_aria(language, "T", true).is_empty());
            assert!(!library_date(language, 2026, 12, 21, Some("14:05")).is_empty());
            assert!(!library_date(language, 2026, 12, 21, None).is_empty());
            assert!(!playlist_started_message(language, 3, 0).is_empty());
            assert!(!playlist_started_message(language, 3, 1).is_empty());
        }
        assert_eq!(
            results_heading(Language::En, "cats", 1),
            "1 result for \"cats\""
        );
        assert_eq!(
            results_heading(Language::En, "cats", 2),
            "2 results for \"cats\""
        );
        assert!(playlist_started_message(Language::Ar, 3, 1).contains("تخطّي"));
        assert_ne!(
            play_aria(Language::En, "T", false),
            play_aria(Language::Ar, "T", false)
        );
        assert!(existing_lookup_error_note(Language::En, "x").contains("You can still start"));
        assert!(existing_lookup_error_note(Language::Ar, "x").contains("التنزيلات"));
    }
}
