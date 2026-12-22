//! Pure playlist entry selection, download request, and display helpers
//! (T-207).
//!
//! All state transitions here are free of DOM/async dependencies so the
//! checkbox selection rules, "select all" behavior, unavailable-entry guards,
//! playlist-keyed reset behavior, and download request building can be
//! unit-tested on the host toolchain.
//!
//! ## Selection contract
//! - Selection is keyed by playlist ID: reducing an action for a different
//!   playlist starts from an empty selection, so switching playlists never
//!   mixes selections.
//! - Only playable entries (available, with a valid 11-character video ID)
//!   can be selected. Unavailable entries are ignored by toggle/select-all and
//!   are always excluded from download requests.
//! - Selected/all download requests preserve original playlist entry order.

use std::collections::BTreeSet;
use std::ops::Range;

use fetchly_shared::Language;
use fetchly_shared::media::{PlaylistEntry, PlaylistInfo, is_valid_video_id};

use crate::app::router::is_valid_playlist_route_id;
use crate::i18n::{MessageKey, playlist_count, t, truncation_notice};

/// Maximum entries tolerated in a playlist response (matches T-203 cap).
pub const MAX_PLAYLIST_PANEL_ENTRIES: usize = 1000;
/// Number of playlist entries rendered per incremental chunk (T-607).
pub const PLAYLIST_ENTRY_CHUNK_SIZE: usize = 50;

/// Clamps a requested visible playlist entry count to the entry total.
pub fn clamped_playlist_visible_count(total: usize, visible_count: usize) -> usize {
    visible_count.min(total)
}

/// Half-open window of playlist entries rendered for a visible count.
pub fn playlist_visible_window(total: usize, visible_count: usize) -> Range<usize> {
    0..clamped_playlist_visible_count(total, visible_count)
}

/// Next visible count after clicking “Show more” (next playlist chunk).
pub fn playlist_next_chunk_count(total: usize, visible_count: usize) -> usize {
    clamped_playlist_visible_count(
        total,
        clamped_playlist_visible_count(total, visible_count)
            .saturating_add(PLAYLIST_ENTRY_CHUNK_SIZE),
    )
}

/// Remaining hidden playlist entries after the current visible window.
pub fn playlist_remaining_entries(total: usize, visible_count: usize) -> usize {
    total.saturating_sub(clamped_playlist_visible_count(total, visible_count))
}

/// Returns `true` when an entry can be played/selected: it is marked
/// available and carries a valid YouTube video ID.
pub fn is_entry_playable(entry: &PlaylistEntry) -> bool {
    entry.available && entry.video_id.as_deref().is_some_and(is_valid_video_id)
}

/// Thumbnail URL derived from a valid video ID only (`i.ytimg.com`).
///
/// Flat playlist metadata has no thumbnail field; the URL is built locally
/// from the validated ID, matching T-204/T-206.
pub fn entry_thumbnail_url(entry: &PlaylistEntry) -> Option<String> {
    let video_id = entry
        .video_id
        .as_deref()
        .filter(|video_id| is_valid_video_id(video_id))?;
    Some(format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"))
}

/// Pure selection delta applied to a playlist's entry set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionAction {
    /// Toggle one entry by its 1-based playlist index.
    Toggle(u32),
    /// Select every playable entry.
    SelectAll,
    /// Clear the selection for the current playlist.
    ClearAll,
}

/// Checkbox selection for one playlist, keyed by playlist ID.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlaylistSelection {
    playlist_id: Option<String>,
    selected_indexes: BTreeSet<u32>,
}

impl PlaylistSelection {
    /// Creates an empty selection without an owning playlist.
    pub fn new() -> Self {
        Self::default()
    }

    /// Playlist ID this selection belongs to, if any.
    pub fn playlist_id(&self) -> Option<&str> {
        self.playlist_id.as_deref()
    }

    /// Number of selected entry indexes.
    pub fn selected_count(&self) -> usize {
        self.selected_indexes.len()
    }

    /// Whether no entry is selected.
    pub fn is_empty(&self) -> bool {
        self.selected_indexes.is_empty()
    }

    /// Whether the given entry index is selected for this selection's
    /// playlist.
    pub fn is_selected(&self, index: u32) -> bool {
        self.selected_indexes.contains(&index)
    }

    /// Whether `index` is selected and belongs to `playlist_id`.
    pub fn is_selected_for(&self, playlist_id: &str, index: u32) -> bool {
        self.playlist_id() == Some(playlist_id) && self.is_selected(index)
    }

    /// Selected indexes in ascending order (playlist index order).
    pub fn selected_indexes(&self) -> impl Iterator<Item = u32> + '_ {
        self.selected_indexes.iter().copied()
    }

    /// Selected playable entries in original playlist entry order.
    pub fn selected_entries<'a>(&self, entries: &'a [PlaylistEntry]) -> Vec<&'a PlaylistEntry> {
        entries
            .iter()
            .filter(|entry| is_entry_playable(entry) && self.is_selected(entry.index))
            .collect()
    }

    /// Whether every playable entry is selected (false when none are
    /// playable).
    pub fn all_available_selected(&self, entries: &[PlaylistEntry]) -> bool {
        let mut available = entries.iter().filter(|entry| is_entry_playable(entry));
        let first = available.next();
        match first {
            Some(first) => {
                self.is_selected(first.index)
                    && available.all(|entry| self.is_selected(entry.index))
            }
            None => false,
        }
    }
}

/// Counts playable entries in original order.
pub fn playable_entry_count(entries: &[PlaylistEntry]) -> usize {
    entries
        .iter()
        .filter(|entry| is_entry_playable(entry))
        .count()
}

/// Applies a selection action for `playlist_id` and returns the new selection.
///
/// When `current` belongs to another playlist the previous selection is
/// discarded. Selected indexes are always intersected with the currently
/// playable entries so stale or unavailable selections cannot survive a
/// playlist reload.
pub fn reduce_selection(
    current: &PlaylistSelection,
    playlist_id: &str,
    entries: &[PlaylistEntry],
    action: SelectionAction,
) -> PlaylistSelection {
    let playable_indexes: BTreeSet<u32> = entries
        .iter()
        .filter(|entry| is_entry_playable(entry))
        .map(|entry| entry.index)
        .collect();

    let mut selected = if current.playlist_id() == Some(playlist_id) {
        current
            .selected_indexes
            .intersection(&playable_indexes)
            .copied()
            .collect()
    } else {
        BTreeSet::new()
    };

    match action {
        SelectionAction::Toggle(index) => {
            if playable_indexes.contains(&index) && !selected.remove(&index) {
                selected.insert(index);
            }
        }
        SelectionAction::SelectAll => {
            selected = playable_indexes;
        }
        SelectionAction::ClearAll => {
            selected.clear();
        }
    }

    PlaylistSelection {
        playlist_id: Some(playlist_id.to_string()),
        selected_indexes: selected,
    }
}

/// Which entries a playlist download action targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaylistDownloadMode {
    /// Only the user's selected playable entries.
    Selected,
    /// Every playable entry in the playlist.
    AllAvailable,
}

/// Download hand-off payload for the Phase 4 playlist download flow (T-403
/// wires the consumer). Entries are cloned in original playlist order and
/// contain only playable entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistDownloadRequest {
    /// Validated playlist ID the entries came from.
    pub playlist_id: String,
    /// Playable entries to download, in original playlist order.
    pub entries: Vec<PlaylistEntry>,
    /// Whether the request came from "Download selected" or "Download all".
    pub mode: PlaylistDownloadMode,
}

impl PlaylistDownloadRequest {
    /// Number of entries in the request.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

/// Builds a download request for the selected entries or all available
/// entries. Returns `None` when there is nothing playable to download or the
/// playlist ID is invalid.
pub fn build_download_request(
    info: &PlaylistInfo,
    selection: &PlaylistSelection,
    mode: PlaylistDownloadMode,
) -> Option<PlaylistDownloadRequest> {
    if !is_valid_playlist_route_id(&info.id) {
        return None;
    }
    let selection_matches = selection.playlist_id() == Some(info.id.as_str());
    let entries: Vec<PlaylistEntry> = match mode {
        PlaylistDownloadMode::Selected => info
            .entries
            .iter()
            .filter(|entry| {
                is_entry_playable(entry) && selection_matches && selection.is_selected(entry.index)
            })
            .cloned()
            .collect(),
        PlaylistDownloadMode::AllAvailable => info
            .entries
            .iter()
            .filter(|entry| is_entry_playable(entry))
            .cloned()
            .collect(),
    };
    if entries.is_empty() {
        return None;
    }
    Some(PlaylistDownloadRequest {
        playlist_id: info.id.clone(),
        entries,
        mode,
    })
}

/// First playable entry in original playlist order, used when opening a
/// playlist route directly.
pub fn first_playable_entry(info: &PlaylistInfo) -> Option<&PlaylistEntry> {
    info.entries.iter().find(|entry| is_entry_playable(entry))
}

/// Validated navigation target for clicking a playlist entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistEntryNavigation {
    /// Validated video ID to play.
    pub video_id: String,
    /// Validated playlist ID kept as the `list` context.
    pub playlist_id: String,
}

/// Builds the watch navigation target for a playable entry. Unavailable
/// entries and invalid IDs return `None`.
pub fn entry_navigation(
    playlist_id: &str,
    entry: &PlaylistEntry,
) -> Option<PlaylistEntryNavigation> {
    if !is_valid_playlist_route_id(playlist_id) || !is_entry_playable(entry) {
        return None;
    }
    let video_id = entry.video_id.clone()?;
    Some(PlaylistEntryNavigation {
        video_id,
        playlist_id: playlist_id.to_string(),
    })
}

/// Human-readable playlist title with a localized fallback.
pub fn display_playlist_title_in(info: &PlaylistInfo, language: Language) -> &str {
    let title = info.title.trim();
    if title.is_empty() {
        t(language, MessageKey::UntitledPlaylist)
    } else {
        title
    }
}

/// English playlist title wrapper.
pub fn display_playlist_title(info: &PlaylistInfo) -> &str {
    display_playlist_title_in(info, Language::En)
}

/// Human-readable playlist channel, if present and non-empty.
pub fn display_playlist_channel(info: &PlaylistInfo) -> Option<&str> {
    info.channel
        .as_deref()
        .map(str::trim)
        .filter(|channel| !channel.is_empty())
}

/// Total item count reported by the source, never smaller than the returned
/// entries length.
pub fn playlist_total_count(info: &PlaylistInfo) -> u32 {
    info.item_count
        .max(u32::try_from(info.entries.len()).unwrap_or(u32::MAX))
}

/// Localized summary line for the playlist entry count.
pub fn playlist_count_label_in(language: Language, info: &PlaylistInfo) -> String {
    playlist_count(language, playlist_total_count(info))
}

/// English count label wrapper.
pub fn playlist_count_label(info: &PlaylistInfo) -> String {
    playlist_count_label_in(Language::En, info)
}

/// Localized notice shown when the T-203 entry cap truncated a large playlist.
pub fn truncation_notice_in(language: Language, info: &PlaylistInfo) -> Option<String> {
    let total = playlist_total_count(info);
    let returned = info.entries.len();
    (total as usize > returned).then(|| truncation_notice(language, returned, total))
}

/// English truncation notice wrapper.
pub fn truncation_notice_en(info: &PlaylistInfo) -> Option<String> {
    truncation_notice_in(Language::En, info)
}

/// Human-readable entry title with a localized fallback.
pub fn display_entry_title_in(entry: &PlaylistEntry, language: Language) -> &str {
    let title = entry.title.trim();
    if title.is_empty() {
        t(language, MessageKey::UntitledEntry)
    } else {
        title
    }
}

/// English entry title wrapper.
pub fn display_entry_title(entry: &PlaylistEntry) -> &str {
    display_entry_title_in(entry, Language::En)
}

/// Human-readable entry channel, if present and non-empty.
pub fn display_entry_channel(entry: &PlaylistEntry) -> Option<&str> {
    entry
        .channel
        .as_deref()
        .map(str::trim)
        .filter(|channel| !channel.is_empty())
}

/// Short UI-safe localized label for why an entry is unavailable, or `None`
/// when the entry is playable. Unknown reason keys map to a generic label so
/// raw engine strings are never rendered.
pub fn unavailable_reason_label_in(
    language: Language,
    entry: &PlaylistEntry,
) -> Option<&'static str> {
    if is_entry_playable(entry) {
        return None;
    }
    let key = match entry.unavailable_reason.as_deref().map(str::trim) {
        Some("deleted") => MessageKey::PlaylistUnavailableDeleted,
        Some("private") => MessageKey::PlaylistUnavailablePrivate,
        Some("missing_id") => MessageKey::PlaylistUnavailableMissingId,
        Some("unavailable") | None => MessageKey::PlaylistUnavailableGeneric,
        Some(_) => MessageKey::PlaylistUnavailableGeneric,
    };
    Some(t(language, key))
}

/// English unavailable-reason wrapper.
pub fn unavailable_reason_label(entry: &PlaylistEntry) -> Option<&'static str> {
    unavailable_reason_label_in(Language::En, entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(index: u32, id: Option<&str>, available: bool, reason: Option<&str>) -> PlaylistEntry {
        PlaylistEntry {
            video_id: id.map(str::to_string),
            index,
            title: format!("Entry {index}"),
            channel: Some("Channel".to_string()),
            duration_seconds: Some(60 + index),
            available,
            unavailable_reason: reason.map(str::to_string),
        }
    }

    fn sample_entries() -> Vec<PlaylistEntry> {
        vec![
            entry(1, Some("dQw4w9WgXcQ"), true, None),
            entry(2, Some("jNQXAC9IVRw"), false, Some("private")),
            entry(3, Some("_OBlgSz8sSM"), true, None),
            entry(4, None, false, Some("deleted")),
            entry(5, None, false, Some("missing_id")),
            entry(6, Some("not-valid"), true, None),
        ]
    }

    fn sample_info(id: &str, entries: Vec<PlaylistEntry>) -> PlaylistInfo {
        PlaylistInfo {
            id: id.to_string(),
            title: "Sample playlist".to_string(),
            channel: Some("Sample channel".to_string()),
            item_count: u32::try_from(entries.len()).unwrap(),
            entries,
        }
    }

    #[test]
    fn reducers_only_select_playable_entries_and_toggle() {
        let entries = sample_entries();
        let playlist = "PLfetchlyTestSmall01";
        let mut selection = reduce_selection(
            &PlaylistSelection::new(),
            playlist,
            &entries,
            SelectionAction::Toggle(1),
        );
        assert_eq!(selection.playlist_id(), Some(playlist));
        assert!(selection.is_selected(1));
        assert_eq!(selection.selected_count(), 1);

        // Unavailable, missing-ID, and invalid-ID entries cannot be selected.
        for blocked in [2, 4, 5, 6, 99] {
            selection = reduce_selection(
                &selection,
                playlist,
                &entries,
                SelectionAction::Toggle(blocked),
            );
            assert!(!selection.is_selected(blocked), "index: {blocked}");
        }
        assert_eq!(selection.selected_count(), 1);

        selection = reduce_selection(&selection, playlist, &entries, SelectionAction::Toggle(1));
        assert!(selection.is_empty());

        selection = reduce_selection(&selection, playlist, &entries, SelectionAction::Toggle(3));
        assert!(selection.is_selected(3));
    }

    #[test]
    fn select_all_clear_all_and_partial_states_work() {
        let entries = sample_entries();
        let playlist = "PLfetchlyTestSmall01";
        let selection = reduce_selection(
            &PlaylistSelection::new(),
            playlist,
            &entries,
            SelectionAction::SelectAll,
        );
        assert_eq!(selection.selected_count(), 2);
        assert!(selection.is_selected(1));
        assert!(selection.is_selected(3));
        assert!(!selection.is_selected(2));
        assert!(selection.all_available_selected(&entries));

        let partial = reduce_selection(&selection, playlist, &entries, SelectionAction::Toggle(3));
        assert!(!partial.all_available_selected(&entries));
        assert_eq!(partial.selected_count(), 1);

        let cleared = reduce_selection(&partial, playlist, &entries, SelectionAction::ClearAll);
        assert!(cleared.is_empty());
        assert!(!cleared.all_available_selected(&entries));

        let none_available = vec![entry(1, None, false, Some("missing_id"))];
        let all_none = reduce_selection(
            &PlaylistSelection::new(),
            playlist,
            &none_available,
            SelectionAction::SelectAll,
        );
        assert!(all_none.is_empty());
        assert!(!all_none.all_available_selected(&none_available));
    }

    #[test]
    fn selection_is_keyed_by_playlist_id_and_prunes_stale_entries() {
        let entries = sample_entries();
        let first = "PLfetchlyTestSmall01";
        let second = "PLfetchlyTestSecond2";
        let selected = reduce_selection(
            &PlaylistSelection::new(),
            first,
            &entries,
            SelectionAction::SelectAll,
        );

        // Same playlist with an entry becoming unavailable drops it.
        let mut changed = entries.clone();
        changed[0].available = false;
        let pruned = reduce_selection(&selected, first, &changed, SelectionAction::Toggle(1));
        assert!(!pruned.is_selected(1));
        // Entry 3 is still playable, so pruning keeps its selection and the
        // unavailable toggle leaves it untouched.
        assert!(pruned.is_selected(3));
        assert_eq!(pruned.selected_count(), 1);

        // Different playlist starts empty and carries the new playlist ID.
        let switched = reduce_selection(&selected, second, &entries, SelectionAction::Toggle(1));
        assert_eq!(switched.playlist_id(), Some(second));
        assert!(switched.is_selected(1));
        assert_eq!(switched.selected_count(), 1);

        let switched_empty =
            reduce_selection(&selected, second, &entries, SelectionAction::ClearAll);
        assert_eq!(switched_empty.playlist_id(), Some(second));
        assert!(switched_empty.is_empty());
    }

    #[test]
    fn download_requests_preserve_order_and_exclude_unavailable_entries() {
        let entries = sample_entries();
        let playlist = "PLfetchlyTestSmall01";
        let info = sample_info(playlist, entries.clone());
        let selection = reduce_selection(
            &PlaylistSelection::new(),
            playlist,
            &entries,
            SelectionAction::Toggle(3),
        );

        let selected = build_download_request(&info, &selection, PlaylistDownloadMode::Selected)
            .expect("selected request");
        assert_eq!(selected.playlist_id, playlist);
        assert_eq!(selected.entry_count(), 1);
        assert_eq!(selected.entries[0].video_id.as_deref(), Some("_OBlgSz8sSM"));
        assert_eq!(selected.entries[0].index, 3);
        assert_eq!(selected.mode, PlaylistDownloadMode::Selected);

        let all = build_download_request(&info, &selection, PlaylistDownloadMode::AllAvailable)
            .expect("all request");
        let indexes: Vec<u32> = all.entries.iter().map(|entry| entry.index).collect();
        assert_eq!(indexes, vec![1, 3]);
        assert_eq!(all.mode, PlaylistDownloadMode::AllAvailable);

        let empty_selection = reduce_selection(
            &PlaylistSelection::new(),
            playlist,
            &entries,
            SelectionAction::ClearAll,
        );
        assert_eq!(
            build_download_request(&info, &empty_selection, PlaylistDownloadMode::Selected),
            None
        );

        // A selection from another playlist is never used for this playlist.
        let other = reduce_selection(
            &PlaylistSelection::new(),
            "PLfetchlyTestSecond2",
            &entries,
            SelectionAction::SelectAll,
        );
        assert_eq!(
            build_download_request(&info, &other, PlaylistDownloadMode::Selected),
            None
        );

        let empty_info = sample_info(playlist, vec![entry(1, None, false, Some("deleted"))]);
        assert_eq!(
            build_download_request(&empty_info, &selection, PlaylistDownloadMode::AllAvailable),
            None
        );
        let invalid_id_info = sample_info("short", entries);
        assert_eq!(
            build_download_request(
                &invalid_id_info,
                &selection,
                PlaylistDownloadMode::AllAvailable
            ),
            None
        );
    }

    #[test]
    fn first_playable_entry_skips_unavailable_and_invalid_ids() {
        let info = sample_info(
            "PLfetchlyTestSmall01",
            vec![
                entry(1, None, false, Some("deleted")),
                entry(2, Some("bad"), true, None),
                entry(3, Some("jNQXAC9IVRw"), false, Some("private")),
                entry(4, Some("dQw4w9WgXcQ"), true, None),
                entry(5, Some("_OBlgSz8sSM"), true, None),
            ],
        );
        let first = first_playable_entry(&info).expect("first available");
        assert_eq!(first.index, 4);
        assert_eq!(first.video_id.as_deref(), Some("dQw4w9WgXcQ"));

        let none = sample_info(
            "PLfetchlyTestSmall01",
            vec![entry(1, None, false, Some("deleted"))],
        );
        assert_eq!(first_playable_entry(&none), None);
    }

    #[test]
    fn entry_navigation_requires_playable_entry_and_valid_playlist_id() {
        let playable = entry(1, Some("dQw4w9WgXcQ"), true, None);
        assert_eq!(
            entry_navigation("PLfetchlyTestSmall01", &playable),
            Some(PlaylistEntryNavigation {
                video_id: "dQw4w9WgXcQ".to_string(),
                playlist_id: "PLfetchlyTestSmall01".to_string(),
            })
        );
        let private = entry(2, Some("jNQXAC9IVRw"), false, Some("private"));
        assert_eq!(entry_navigation("PLfetchlyTestSmall01", &private), None);
        assert_eq!(entry_navigation("short", &playable), None);
        let invalid_id = entry(3, Some("short"), true, None);
        assert_eq!(entry_navigation("PLfetchlyTestSmall01", &invalid_id), None);
    }

    #[test]
    fn display_helpers_have_fallbacks_and_safe_labels() {
        let mut info = sample_info(
            "PLfetchlyTestSmall01",
            vec![
                entry(1, Some("dQw4w9WgXcQ"), true, None),
                entry(2, Some("jNQXAC9IVRw"), false, Some("private")),
            ],
        );
        assert_eq!(display_playlist_title(&info), "Sample playlist");
        assert_eq!(display_playlist_channel(&info), Some("Sample channel"));
        assert_eq!(playlist_count_label(&info), "2 entries");
        assert_eq!(truncation_notice_in(Language::En, &info), None);

        info.title = "   ".to_string();
        info.channel = Some(String::new());
        assert_eq!(display_playlist_title(&info), "Untitled playlist");
        assert_eq!(display_playlist_channel(&info), None);

        info.item_count = 1005;
        assert_eq!(playlist_count_label(&info), "1005 entries");
        assert_eq!(
            truncation_notice_en(&info).as_deref(),
            Some("Showing the first 2 of 1005 entries.")
        );

        info.item_count = 1;
        assert_eq!(playlist_count_label(&info), "2 entries");

        assert_eq!(unavailable_reason_label(&info.entries[0]), None);
        assert_eq!(
            unavailable_reason_label(&info.entries[1]),
            Some("Private video")
        );
        for (reason, expected) in [
            ("deleted", "Deleted video"),
            ("private", "Private video"),
            ("missing_id", "Missing video ID"),
            ("unavailable", "Unavailable video"),
            ("something-raw-from-engine", "Unavailable video"),
        ] {
            let item = entry(9, None, false, Some(reason));
            assert_eq!(unavailable_reason_label(&item), Some(expected));
        }
        let no_reason = entry(9, None, false, None);
        assert_eq!(
            unavailable_reason_label(&no_reason),
            Some("Unavailable video")
        );

        let mut missing_title = entry(9, Some("dQw4w9WgXcQ"), true, None);
        missing_title.title = "  ".to_string();
        missing_title.channel = None;
        assert_eq!(display_entry_title(&missing_title), "Untitled entry");
        assert_eq!(display_entry_channel(&missing_title), None);

        let mut arabic_info = sample_info("PLfetchlyTestSmall01", Vec::new());
        arabic_info.title = "   ".to_string();
        arabic_info.item_count = 3;
        assert_eq!(
            display_playlist_title_in(&arabic_info, Language::Ar),
            t(Language::Ar, MessageKey::UntitledPlaylist)
        );
        assert_eq!(
            playlist_count_label_in(Language::Ar, &arabic_info),
            "3 عنصرًا"
        );
        assert_eq!(
            unavailable_reason_label_in(Language::Ar, &info.entries[1]),
            Some(t(Language::Ar, MessageKey::PlaylistUnavailablePrivate))
        );
    }

    #[test]
    fn thumbnails_are_derived_only_from_valid_video_ids() {
        let valid = entry(1, Some("dQw4w9WgXcQ"), true, None);
        assert_eq!(
            entry_thumbnail_url(&valid).as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
        );
        let private = entry(2, Some("jNQXAC9IVRw"), false, Some("private"));
        assert_eq!(
            entry_thumbnail_url(&private).as_deref(),
            Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
        );
        let missing = entry(3, None, false, Some("deleted"));
        assert_eq!(entry_thumbnail_url(&missing), None);
        let invalid = entry(4, Some("short"), true, None);
        assert_eq!(entry_thumbnail_url(&invalid), None);
    }

    #[test]
    fn selected_and_available_entries_keep_original_order() {
        let entries = vec![
            entry(10, Some("dQw4w9WgXcQ"), true, None),
            entry(2, Some("jNQXAC9IVRw"), true, None),
            entry(7, Some("_OBlgSz8sSM"), false, Some("private")),
        ];
        let selection = PlaylistSelection {
            playlist_id: Some("PLfetchlyTestSmall01".to_string()),
            selected_indexes: [2, 10].into_iter().collect(),
        };
        let selected: Vec<u32> = selection
            .selected_entries(&entries)
            .iter()
            .map(|entry| entry.index)
            .collect();
        assert_eq!(selected, vec![10, 2]);
        assert_eq!(playable_entry_count(&entries), 2);
        assert!(!entries.is_empty());
        assert_eq!(MAX_PLAYLIST_PANEL_ENTRIES, 1000);
    }

    #[test]
    fn playlist_chunk_window_helpers_handle_large_lists() {
        assert_eq!(PLAYLIST_ENTRY_CHUNK_SIZE, 50);
        assert_eq!(
            playlist_visible_window(250, PLAYLIST_ENTRY_CHUNK_SIZE),
            0..50
        );
        assert_eq!(playlist_remaining_entries(250, 50), 200);
        let next = playlist_next_chunk_count(250, 50);
        assert_eq!(next, 100);
        assert_eq!(playlist_visible_window(250, next), 0..100);
        let final_count = playlist_next_chunk_count(250, 200);
        assert_eq!(final_count, 250);
        assert_eq!(playlist_visible_window(250, final_count), 0..250);
        assert_eq!(playlist_remaining_entries(250, final_count), 0);
        assert_eq!(playlist_next_chunk_count(250, final_count), 250);
        // Small/empty playlists clamp to the actual entry count.
        assert_eq!(playlist_visible_window(12, 50), 0..12);
        assert_eq!(playlist_next_chunk_count(12, 50), 12);
        assert_eq!(playlist_remaining_entries(12, 50), 0);
        assert_eq!(playlist_visible_window(0, 50), 0..0);
        assert_eq!(clamped_playlist_visible_count(12, 99), 12);
    }
}
