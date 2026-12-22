//! Pure search, filter, display, and action-state helpers for the Library
//! page (T-503).
//!
//! Every helper here is free of DOM/async dependencies so filtering, playlist
//! options, formatting, delete-confirmation copy, pending action tracking, and
//! refresh coalescing can be unit-tested on the host toolchain. The helpers
//! only read UI-safe fields of [`LibraryItem`] (title, channel, duration,
//! playlist ID/index, size, quality, format, downloaded time, and status);
//! `file_path` is never formatted, searched, or returned.

#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use fetchly_shared::{Language, LibraryItem, LibraryItemStatus};

use crate::i18n::{
    MessageKey, format_bytes as localized_bytes, library_count_label, library_date, playlist_badge,
    playlist_index_badge, t,
};

/// Maximum search query length in characters (matches the core library query
/// limit so local filtering behaves like the SQLite filter).
pub const MAX_QUERY_CHARS: usize = 200;
/// Maximum displayed characters of an unknown quality token.
pub const MAX_QUALITY_CHARS: usize = 32;
/// Maximum displayed characters of a format/extension token.
pub const MAX_FORMAT_CHARS: usize = 16;
/// Maximum displayed characters of a playlist ID token.
pub const MAX_PLAYLIST_TOKEN_CHARS: usize = 80;
/// Maximum displayed characters of a playlist title label.
pub const MAX_PLAYLIST_LABEL_CHARS: usize = 120;
/// Number of library cards rendered per incremental chunk (T-607).
pub const LIBRARY_ITEM_CHUNK_SIZE: usize = 50;

/// Trims and bounds a search query while preserving Unicode/Arabic text.
pub fn normalize_query(query: &str) -> String {
    query.trim().chars().take(MAX_QUERY_CHARS).collect()
}

/// ASCII lowercase helper that leaves Arabic and other Unicode characters
/// untouched (matching SQLite `LIKE` ASCII case-insensitivity).
fn ascii_fold(value: &str) -> String {
    value.to_ascii_lowercase()
}

/// ASCII-only case-insensitive substring search without allocating a folded
/// copy of every candidate string (matches `to_ascii_lowercase().contains`).
fn ascii_case_insensitive_contains(haystack: &str, folded_needle: &str) -> bool {
    let needle = folded_needle.as_bytes();
    if needle.is_empty() {
        return true;
    }
    let haystack = haystack.as_bytes();
    if needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(byte, expected)| byte.to_ascii_lowercase() == *expected)
    })
}

fn matches_folded_query(item: &LibraryItem, folded_needle: &str) -> bool {
    if folded_needle.is_empty() {
        return true;
    }
    if ascii_case_insensitive_contains(&item.title, folded_needle) {
        return true;
    }
    item.channel
        .as_deref()
        .is_some_and(|channel| ascii_case_insensitive_contains(channel, folded_needle))
}

fn matches_filters(item: &LibraryItem, folded_needle: &str, playlist_filter: Option<&str>) -> bool {
    playlist_filter.is_none_or(|playlist_id| item.playlist_id.as_deref() == Some(playlist_id))
        && matches_folded_query(item, folded_needle)
}

/// Returns `true` when the item matches the already-normalized search needle
/// in its title or channel. Paths and IDs are never searched.
pub fn matches_normalized_query(item: &LibraryItem, normalized_query: &str) -> bool {
    matches_folded_query(item, &ascii_fold(normalized_query))
}

/// Filters library items by title/channel query and exact playlist ID while
/// preserving the input (newest-first) order.
pub fn filter_items(
    items: &[LibraryItem],
    query: &str,
    playlist_id: Option<&str>,
) -> Vec<LibraryItem> {
    let folded = ascii_fold(&normalize_query(query));
    let playlist_filter = playlist_id.map(str::trim).filter(|id| !id.is_empty());
    items
        .iter()
        .filter(|item| matches_filters(item, &folded, playlist_filter))
        .cloned()
        .collect()
}

/// Filtered library item IDs in input order without cloning full items
/// (T-607: used by the Library page on every search keystroke).
pub fn filter_item_ids(
    items: &[LibraryItem],
    query: &str,
    playlist_id: Option<&str>,
) -> Vec<String> {
    let folded = ascii_fold(&normalize_query(query));
    let playlist_filter = playlist_id.map(str::trim).filter(|id| !id.is_empty());
    items
        .iter()
        .filter(|item| matches_filters(item, &folded, playlist_filter))
        .map(|item| item.id.clone())
        .collect()
}

/// Clamps a requested visible library card count to the filtered total.
pub fn clamped_library_visible_count(total: usize, visible_count: usize) -> usize {
    visible_count.min(total)
}

/// Half-open window of library cards rendered for a visible count.
pub fn library_visible_window(total: usize, visible_count: usize) -> Range<usize> {
    0..clamped_library_visible_count(total, visible_count)
}

/// Next visible count after “Show more” (next library chunk).
pub fn library_next_chunk_count(total: usize, visible_count: usize) -> usize {
    clamped_library_visible_count(
        total,
        clamped_library_visible_count(total, visible_count).saturating_add(LIBRARY_ITEM_CHUNK_SIZE),
    )
}

/// Remaining hidden library cards after the current visible window.
pub fn library_remaining_items(total: usize, visible_count: usize) -> usize {
    total.saturating_sub(clamped_library_visible_count(total, visible_count))
}

/// One option of the library playlist filter dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistFilterOption {
    /// Stable playlist ID used as the filter value (never a path).
    pub id: String,
    /// Safe display label: the playlist title when known, else the playlist ID.
    pub label: String,
}

/// Unique playlist options present in the items, labeled with the playlist
/// title when known (falling back to the playlist ID).
pub fn playlist_options(items: &[LibraryItem]) -> Vec<PlaylistFilterOption> {
    let mut entries: BTreeMap<String, Option<String>> = BTreeMap::new();
    for item in items {
        let Some(id) = item
            .playlist_id
            .as_deref()
            .and_then(|id| safe_token(id, MAX_PLAYLIST_TOKEN_CHARS))
        else {
            continue;
        };
        let title = item
            .playlist_title
            .as_deref()
            .and_then(|title| sanitize_display_label(title, MAX_PLAYLIST_LABEL_CHARS));
        let existing = entries.entry(id).or_insert(None);
        if existing.is_none() {
            *existing = title;
        }
    }
    let mut options: Vec<PlaylistFilterOption> = entries
        .into_iter()
        .map(|(id, title)| PlaylistFilterOption {
            label: title.unwrap_or_else(|| id.clone()),
            id,
        })
        .collect();
    options.sort_by(|a, b| {
        a.label
            .to_ascii_lowercase()
            .cmp(&b.label.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    options
}

/// Returns `true` when a search query or playlist filter is active.
pub fn has_active_filters(query: &str, playlist_id: Option<&str>) -> bool {
    !normalize_query(query).is_empty() || playlist_id.is_some_and(|id| !id.trim().is_empty())
}

/// Localized accessible result-count text for the filtered grid.
pub fn count_label_in(language: Language, total: usize, visible: usize, filtered: bool) -> String {
    library_count_label(language, total, visible, filtered)
}

/// English count-label wrapper.
pub fn count_label(total: usize, visible: usize, filtered: bool) -> String {
    count_label_in(Language::En, total, visible, filtered)
}

/// Safe title fallback: trimmed title, then trimmed video ID, then the
/// localized untitled fallback.
pub fn display_title_in(item: &LibraryItem, language: Language) -> &str {
    let title = item.title.trim();
    if !title.is_empty() {
        return title;
    }
    let video_id = item.video_id.trim();
    if !video_id.is_empty() {
        return video_id;
    }
    t(language, MessageKey::UntitledVideo)
}

/// English title wrapper.
pub fn display_title(item: &LibraryItem) -> &str {
    display_title_in(item, Language::En)
}

/// Trimmed channel name, hidden when absent or blank.
pub fn display_channel(item: &LibraryItem) -> Option<&str> {
    item.channel
        .as_deref()
        .map(str::trim)
        .filter(|channel| !channel.is_empty())
}

/// Localized byte count using binary units.
pub fn format_bytes_in(language: Language, bytes: u64) -> String {
    localized_bytes(language, bytes)
}

/// English byte-count wrapper.
pub fn format_bytes(bytes: u64) -> String {
    format_bytes_in(Language::En, bytes)
}

/// Localized file size label, hidden when the core recorded zero.
pub fn display_file_size_in(language: Language, item: &LibraryItem) -> Option<String> {
    (item.file_size_bytes > 0).then(|| format_bytes_in(language, item.file_size_bytes))
}

/// English file-size wrapper.
pub fn display_file_size(item: &LibraryItem) -> Option<String> {
    display_file_size_in(Language::En, item)
}

/// Formats a video duration in whole seconds as `m:ss` or `h:mm:ss`.
pub fn format_video_duration(duration_seconds: Option<u32>) -> Option<String> {
    let total = duration_seconds?;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        Some(format!("{hours}:{minutes:02}:{seconds:02}"))
    } else {
        Some(format!("{minutes}:{seconds:02}"))
    }
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// Trims, strips control/bidi characters, rejects path-like tokens, and bounds
/// an untrusted display token.
fn safe_token(raw: &str, max_chars: usize) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['/', '\\']) {
        return None;
    }
    let sanitized: String = trimmed
        .chars()
        .filter(|ch| !ch.is_control() && !is_bidi_control(*ch))
        .take(max_chars)
        .collect();
    let sanitized = sanitized.trim();
    (!sanitized.is_empty()).then(|| sanitized.to_owned())
}

/// Human-readable quality label for the library quality wire value.
///
/// Known preset labels map to display text (`best` → `Best available`,
/// `audioM4a` → `Audio only (M4A)`); unknown legacy values are displayed as
/// safe bounded tokens with control characters stripped.
pub fn quality_label_in(language: Language, quality: Option<&str>) -> Option<String> {
    let raw = quality?.trim();
    if raw.is_empty() {
        return None;
    }
    let known = match raw {
        "best" => Some(t(language, MessageKey::QualityLabelBest)),
        "1080p" => Some(t(language, MessageKey::QualityLabel1080)),
        "720p" => Some(t(language, MessageKey::QualityLabel720)),
        "480p" => Some(t(language, MessageKey::QualityLabel480)),
        "360p" => Some(t(language, MessageKey::QualityLabel360)),
        "audioM4a" => Some(t(language, MessageKey::QualityLabelAudio)),
        _ => None,
    };
    match known {
        Some(label) => Some(label.to_owned()),
        None => safe_token(raw, MAX_QUALITY_CHARS),
    }
}

/// English quality-label wrapper.
pub fn quality_label(quality: Option<&str>) -> Option<String> {
    quality_label_in(Language::En, quality)
}

/// Uppercase container/format label (`mp4` → `MP4`, `m4a` → `M4A`).
pub fn format_label(format: Option<&str>) -> Option<String> {
    let raw = format?.trim().trim_start_matches('.');
    let token = safe_token(raw, MAX_FORMAT_CHARS)?;
    let upper = token.to_ascii_uppercase();
    (!upper.is_empty()).then_some(upper)
}

/// 1-based playlist index label (`#1`).
pub fn playlist_index_label(index: Option<u32>) -> Option<String> {
    index.map(|index| format!("#{index}"))
}

/// Strips control/bidi/line-separator characters, trims, and bounds a safe
/// text label while preserving Arabic, other Unicode, and emoji.
fn sanitize_display_label(raw: &str, max_chars: usize) -> Option<String> {
    let sanitized: String = raw
        .trim()
        .chars()
        .filter(|ch| {
            !ch.is_control() && !is_bidi_control(*ch) && !matches!(*ch, '\u{2028}' | '\u{2029}')
        })
        .take(max_chars)
        .collect();
    let trimmed = sanitized.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Safe display label for an item's playlist: the sanitized playlist title
/// when known, falling back to the sanitized playlist ID. Returns `None` when
/// the item has no safe playlist ID (or no playlist at all).
pub fn playlist_display_label(item: &LibraryItem) -> Option<String> {
    let safe_id = item
        .playlist_id
        .as_deref()
        .and_then(|id| safe_token(id, MAX_PLAYLIST_TOKEN_CHARS))?;
    let title = item
        .playlist_title
        .as_deref()
        .and_then(|title| sanitize_display_label(title, MAX_PLAYLIST_LABEL_CHARS));
    Some(title.unwrap_or(safe_id))
}

/// Localized playlist/index badge label when the item came from a playlist.
pub fn playlist_badge_label_in(language: Language, item: &LibraryItem) -> Option<String> {
    match (playlist_display_label(item), item.playlist_index) {
        (Some(label), Some(index)) => Some(playlist_badge(language, &label, Some(index))),
        (Some(label), None) => Some(playlist_badge(language, &label, None)),
        (None, Some(index)) => Some(playlist_index_badge(language, index)),
        (None, None) => None,
    }
}

/// English playlist badge wrapper.
pub fn playlist_badge_label(item: &LibraryItem) -> Option<String> {
    playlist_badge_label_in(Language::En, item)
}

fn parse_two_digit(text: &str) -> Option<u32> {
    if text.len() != 2 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn format_utc_time(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches(['Z', 'z']);
    let trimmed = trimmed.strip_suffix("+00:00").unwrap_or(trimmed);
    let core = trimmed.split('.').next().unwrap_or(trimmed);
    let mut parts = core.split(':');
    let hour = parse_two_digit(parts.next()?)?;
    let minute = parse_two_digit(parts.next()?)?;
    if let Some(seconds) = parts.next() {
        let _ = parse_two_digit(seconds)?;
    }
    if parts.next().is_some() || hour > 23 || minute > 59 {
        return None;
    }
    Some(format!("{hour:02}:{minute:02}"))
}

/// Localized UTC ISO-8601 download timestamp for display (for example
/// `"Dec 21, 2026 · 14:05 UTC"` / `"21 ديسمبر 2026 · 14:05 UTC"`), or `None`
/// when missing/invalid.
///
/// Deterministic on the host toolchain: dates are formatted in UTC without
/// relying on JavaScript `Intl` or the local timezone. A valid date with an
/// unparseable time falls back to the date only.
pub fn download_date_label_in(language: Language, downloaded_at: &str) -> Option<String> {
    let raw = downloaded_at.trim();
    if raw.is_empty() {
        return None;
    }
    let (date_part, time_part) = match raw.split_once('T').or_else(|| raw.split_once(' ')) {
        Some((date, time)) => (date, Some(time)),
        None => (raw, None),
    };
    let mut date_parts = date_part.split('-');
    let year_text = date_parts.next()?;
    let month_text = date_parts.next()?;
    let day_text = date_parts.next()?;
    if date_parts.next().is_some() {
        return None;
    }
    if year_text.len() != 4 || month_text.len() != 2 || day_text.len() != 2 {
        return None;
    }
    let year: u32 = year_text.parse().ok()?;
    let month: u32 = month_text.parse().ok()?;
    let day: u32 = day_text.parse().ok()?;
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let Some(time_part) = time_part else {
        return Some(library_date(language, year, month, day, None));
    };
    if time_part.trim().is_empty() {
        return None;
    }
    match format_utc_time(time_part) {
        Some(time) => Some(library_date(language, year, month, day, Some(&time))),
        None => Some(library_date(language, year, month, day, None)),
    }
}

/// English download-date wrapper.
pub fn download_date_label(downloaded_at: &str) -> Option<String> {
    download_date_label_in(Language::En, downloaded_at)
}

/// Dictionary key for an item availability status label.
pub const fn status_label_key(status: LibraryItemStatus) -> MessageKey {
    match status {
        LibraryItemStatus::Available => MessageKey::LibraryStatusAvailable,
        LibraryItemStatus::Missing => MessageKey::LibraryStatusMissing,
    }
}

/// Localized human-readable label for an item availability status.
pub const fn status_label_in(language: Language, status: LibraryItemStatus) -> &'static str {
    t(language, status_label_key(status))
}

/// English status-label wrapper.
pub const fn status_label(status: LibraryItemStatus) -> &'static str {
    status_label_in(Language::En, status)
}

/// Stable wire string for data attributes.
pub const fn status_wire(status: LibraryItemStatus) -> &'static str {
    match status {
        LibraryItemStatus::Available => "available",
        LibraryItemStatus::Missing => "missing",
    }
}

/// Whether the library item's file is missing on disk.
pub fn is_missing(item: &LibraryItem) -> bool {
    item.status == LibraryItemStatus::Missing
}

/// Copy shown in the delete/remove confirmation dialog for an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteDialogCopy {
    /// Safe display title of the targeted item.
    pub item_title: String,
    /// Whether the item's file was already missing.
    pub is_missing: bool,
    /// Modal heading.
    pub title: &'static str,
    /// Explicit warning/explanation text.
    pub description: &'static str,
    /// Label of the destructive confirm button.
    pub confirm_label: &'static str,
    /// Label of the cancel/keep button.
    pub cancel_label: &'static str,
    /// `deleteFile` value sent to `library_delete` (always `true`; the core
    /// removes only the record when the file is already missing).
    pub delete_file: bool,
}

/// Localized confirmation copy and delete mode for a library item.
///
/// Available items warn that the file is permanently deleted from disk and
/// removed from the library (cannot be undone). Missing items explain that the
/// file is already missing and only the library record is removed.
pub fn delete_dialog_copy_in(language: Language, item: &LibraryItem) -> DeleteDialogCopy {
    let missing = is_missing(item);
    DeleteDialogCopy {
        item_title: display_title_in(item, language).to_owned(),
        is_missing: missing,
        title: t(
            language,
            if missing {
                MessageKey::LibraryDeleteMissingTitle
            } else {
                MessageKey::LibraryDeleteTitle
            },
        ),
        description: t(
            language,
            if missing {
                MessageKey::LibraryDeleteMissingDescription
            } else {
                MessageKey::LibraryDeleteDescription
            },
        ),
        confirm_label: t(
            language,
            if missing {
                MessageKey::LibraryDeleteMissingConfirm
            } else {
                MessageKey::LibraryDeleteConfirm
            },
        ),
        cancel_label: t(language, MessageKey::CommonCancel),
        delete_file: true,
    }
}

/// English delete-dialog copy wrapper.
pub fn delete_dialog_copy(item: &LibraryItem) -> DeleteDialogCopy {
    delete_dialog_copy_in(Language::En, item)
}

/// Per-item pending action tracking for reveal and delete operations (pure so
/// transitions and duplicate-click rejection can be unit-tested).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PendingActions {
    play: BTreeSet<String>,
    reveal: BTreeSet<String>,
    delete: BTreeSet<String>,
}

impl PendingActions {
    /// Creates empty pending sets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks opening the item in the system video player pending. Rejects empty
    /// IDs and any action already in flight for that item.
    pub fn begin_play(&mut self, item_id: &str) -> bool {
        if item_id.is_empty() || self.is_any_pending(item_id) {
            return false;
        }
        self.play.insert(item_id.to_owned());
        true
    }

    /// Clears play pending for an item.
    pub fn finish_play(&mut self, item_id: &str) -> bool {
        self.play.remove(item_id)
    }

    /// Whether opening in the system video player is pending for the item.
    pub fn is_play_pending(&self, item_id: &str) -> bool {
        self.play.contains(item_id)
    }

    /// Marks reveal pending for an item. Rejects empty IDs and any action
    /// already in flight for that item.
    pub fn begin_reveal(&mut self, item_id: &str) -> bool {
        if item_id.is_empty() || self.is_any_pending(item_id) {
            return false;
        }
        self.reveal.insert(item_id.to_owned());
        true
    }

    /// Clears reveal pending for an item.
    pub fn finish_reveal(&mut self, item_id: &str) -> bool {
        self.reveal.remove(item_id)
    }

    /// Marks delete pending for an item. Rejects empty IDs and any action
    /// already in flight for that item.
    pub fn begin_delete(&mut self, item_id: &str) -> bool {
        if item_id.is_empty() || self.is_any_pending(item_id) {
            return false;
        }
        self.delete.insert(item_id.to_owned());
        true
    }

    /// Clears delete pending for an item.
    pub fn finish_delete(&mut self, item_id: &str) -> bool {
        self.delete.remove(item_id)
    }

    /// Whether reveal is pending for the item.
    pub fn is_reveal_pending(&self, item_id: &str) -> bool {
        self.reveal.contains(item_id)
    }

    /// Whether delete is pending for the item.
    pub fn is_delete_pending(&self, item_id: &str) -> bool {
        self.delete.contains(item_id)
    }

    /// Whether any action is pending for the item.
    pub fn is_any_pending(&self, item_id: &str) -> bool {
        self.is_play_pending(item_id)
            || self.is_reveal_pending(item_id)
            || self.is_delete_pending(item_id)
    }

    /// Whether any play/reveal/delete action is pending for any item.
    pub fn has_any(&self) -> bool {
        !self.play.is_empty() || !self.reveal.is_empty() || !self.delete.is_empty()
    }
}

/// Outcome of requesting a completion-triggered refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshStart {
    /// A new fetch generation was started.
    Started(u64),
    /// A fetch was already in flight; a single follow-up reload was queued.
    Coalesced,
}

/// Outcome of finishing a library fetch generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshFinish {
    /// Response belongs to a superseded generation and must be ignored.
    Stale,
    /// Response is current and may be applied; no follow-up needed.
    Applied,
    /// Response is current; apply it and start the follow-up generation.
    AppliedAndReload(u64),
}

/// Pure generation guard/coalescer for library reloads.
///
/// Completed-download events arriving while a fetch is in flight are coalesced
/// into one follow-up reload. Stale responses from superseded generations
/// (for example after an explicit Refresh) are ignored. A manual start clears
/// any queued follow-up because the new request already sees current data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshState {
    next_generation: u64,
    in_flight: Option<u64>,
    queued_reload: bool,
}

impl RefreshState {
    /// Creates an idle tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new generation, superseding any in-flight request and
    /// clearing a queued follow-up reload.
    pub fn start(&mut self) -> u64 {
        self.next_generation = self.next_generation.saturating_add(1);
        self.in_flight = Some(self.next_generation);
        self.queued_reload = false;
        self.next_generation
    }

    /// Whether the generation is the currently active request.
    pub fn is_current(&self, generation: u64) -> bool {
        self.in_flight == Some(generation)
    }

    /// Returns whether a fetch is currently in flight.
    pub fn is_in_flight(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Requests a reload after a download completed event.
    pub fn request_completion_reload(&mut self) -> RefreshStart {
        if self.in_flight.is_some() {
            self.queued_reload = true;
            RefreshStart::Coalesced
        } else {
            RefreshStart::Started(self.start())
        }
    }

    /// Completes a generation, ignoring stale responses and starting a queued
    /// follow-up reload when needed.
    pub fn finish(&mut self, generation: u64) -> RefreshFinish {
        if self.in_flight != Some(generation) {
            return RefreshFinish::Stale;
        }
        self.in_flight = None;
        if self.queued_reload {
            self.queued_reload = false;
            RefreshFinish::AppliedAndReload(self.start())
        } else {
            RefreshFinish::Applied
        }
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{Language, LibraryItem, LibraryItemStatus};

    use super::*;

    fn item(id: &str, title: &str, channel: Option<&str>) -> LibraryItem {
        LibraryItem {
            id: id.into(),
            download_id: None,
            video_id: format!("vid{id}"),
            playlist_id: None,
            playlist_title: None,
            playlist_index: None,
            title: title.into(),
            channel: channel.map(str::to_string),
            duration_seconds: Some(213),
            file_path: format!("/secret/downloads/{id}.mp4"),
            file_size_bytes: 21_082_324,
            status: LibraryItemStatus::Available,
            quality: Some("720p".into()),
            format: Some("mp4".into()),
            downloaded_at: "2026-12-21T00:00:00Z".into(),
        }
    }

    fn sample_items() -> Vec<LibraryItem> {
        let mut first = item("1", "Example video", Some("Example channel"));
        first.playlist_id = Some("PLfetchlyTestSmall01".into());
        first.playlist_title = Some("Public Domain Short Films (Sample)".into());
        first.playlist_index = Some(1);
        let mut second = item("2", "Another clip", Some("Second channel"));
        second.playlist_id = Some("PLfetchlyTestSmall01".into());
        second.playlist_title = Some("Public Domain Short Films (Sample)".into());
        second.playlist_index = Some(2);
        let third = item("3", "Single download", None);
        let mut fourth = item("4", "فيديو تجريبي", Some("قناة تجريبية"));
        fourth.playlist_id = Some("PLfetchlyTestSecond2".into());
        fourth.playlist_title = Some("Second Playlist".into());
        fourth.playlist_index = Some(3);
        vec![fourth, third, second, first]
    }

    #[test]
    fn normalize_query_trims_bounds_and_preserves_unicode() {
        assert_eq!(normalize_query("  cats  "), "cats");
        assert_eq!(normalize_query("\t\n "), "");
        assert_eq!(normalize_query("فيديو تجريبي"), "فيديو تجريبي");
        let long = "a".repeat(MAX_QUERY_CHARS + 50);
        assert_eq!(normalize_query(&long).chars().count(), MAX_QUERY_CHARS);
        let arabic_long = "ب".repeat(MAX_QUERY_CHARS + 10);
        assert_eq!(
            normalize_query(&arabic_long).chars().count(),
            MAX_QUERY_CHARS
        );
    }

    #[test]
    fn search_matches_title_and_channel_case_insensitively() {
        let items = sample_items();
        let ids =
            |results: Vec<LibraryItem>| results.into_iter().map(|item| item.id).collect::<Vec<_>>();

        assert_eq!(ids(filter_items(&items, "EXAMPLE", None)), vec!["1"]);
        assert_eq!(ids(filter_items(&items, "  example  ", None)), vec!["1"]);
        assert_eq!(ids(filter_items(&items, "channel", None)), vec!["2", "1"]);
        assert_eq!(ids(filter_items(&items, "second channel", None)), vec!["2"]);
        assert_eq!(
            ids(filter_items(&items, "noghost", None)),
            Vec::<String>::new()
        );
        assert_eq!(
            ids(filter_items(&items, "", None)),
            vec!["4", "3", "2", "1"]
        );
    }

    #[test]
    fn search_matches_arabic_text_in_title_and_channel() {
        let items = sample_items();
        let by_title: Vec<String> = filter_items(&items, "تجريبي", None)
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(by_title, vec!["4"]);
        let by_channel: Vec<String> = filter_items(&items, "قناة", None)
            .into_iter()
            .map(|item| item.id)
            .collect();
        assert_eq!(by_channel, vec!["4"]);
        assert!(filter_items(&items, "غير موجود", None).is_empty());
    }

    #[test]
    fn search_never_matches_file_paths_or_ids() {
        let items = sample_items();
        assert!(filter_items(&items, "secret/downloads", None).is_empty());
        assert!(filter_items(&items, "/secret", None).is_empty());
        // A single item's channel/title don't contain its ID.
        assert!(filter_items(&items, "vid1", None).is_empty());
    }

    #[test]
    fn playlist_filter_combines_with_query_and_preserves_order() {
        let items = sample_items();
        let ids =
            |results: Vec<LibraryItem>| results.into_iter().map(|item| item.id).collect::<Vec<_>>();

        assert_eq!(
            ids(filter_items(&items, "", Some("PLfetchlyTestSmall01"))),
            vec!["2", "1"]
        );
        assert_eq!(
            ids(filter_items(
                &items,
                "example",
                Some("PLfetchlyTestSmall01")
            )),
            vec!["1"]
        );
        assert_eq!(
            ids(filter_items(&items, "تجريبي", Some("PLfetchlyTestSecond2"))),
            vec!["4"]
        );
        assert!(filter_items(&items, "", Some("PLmissing")).is_empty());
        assert!(filter_items(&items, "single", Some("PLfetchlyTestSmall01")).is_empty());
        // Empty/blank playlist values behave like no playlist filter.
        assert_eq!(filter_items(&items, "", Some("  ")).len(), 4);
    }

    #[test]
    fn playlist_options_use_titles_fall_back_to_ids_and_sort_by_label() {
        let mut items = sample_items();
        let mut blank = item("5", "Blank playlist id", None);
        blank.playlist_id = Some("   ".into());
        blank.playlist_title = Some("Should be ignored".into());
        items.push(blank);
        let mut duplicate = item("6", "Duplicate playlist", None);
        duplicate.playlist_id = Some("PLfetchlyTestSmall01".into());
        items.push(duplicate);
        let mut untitled = item("7", "Untitled playlist", None);
        untitled.playlist_id = Some("PLfetchlyTestUntitled".into());
        untitled.playlist_title = Some("  \u{200F}\u{0007}  ".into());
        items.push(untitled);
        let mut unsafe_id = item("8", "Unsafe playlist id", None);
        unsafe_id.playlist_id = Some("/secret/playlist".into());
        unsafe_id.playlist_title = Some("Hidden".into());
        items.push(unsafe_id);

        assert_eq!(
            playlist_options(&items),
            vec![
                PlaylistFilterOption {
                    id: "PLfetchlyTestUntitled".into(),
                    label: "PLfetchlyTestUntitled".into(),
                },
                PlaylistFilterOption {
                    id: "PLfetchlyTestSmall01".into(),
                    label: "Public Domain Short Films (Sample)".into(),
                },
                PlaylistFilterOption {
                    id: "PLfetchlyTestSecond2".into(),
                    label: "Second Playlist".into(),
                },
            ]
        );
        assert!(playlist_options(&[item("9", "No playlist", None)]).is_empty());
        assert!(playlist_options(&[]).is_empty());
    }

    #[test]
    fn active_filters_and_count_labels_are_accessible() {
        assert!(!has_active_filters("", None));
        assert!(!has_active_filters("   ", Some("  ")));
        assert!(has_active_filters("cats", None));
        assert!(has_active_filters("", Some("PLfetchlyTestSmall01")));

        assert_eq!(count_label(0, 0, false), "0 items");
        assert_eq!(count_label(1, 1, false), "1 item");
        assert_eq!(count_label(3, 3, false), "3 items");
        assert_eq!(count_label(3, 2, true), "Showing 2 of 3 items");
        assert_eq!(count_label(1, 0, true), "Showing 0 of 1 item");
    }

    #[test]
    fn title_and_channel_fallbacks_are_trimmed_and_safe() {
        let mut value = item("1", "  Example video  ", Some("  Example channel  "));
        assert_eq!(display_title(&value), "Example video");
        assert_eq!(display_channel(&value), Some("Example channel"));

        value.title = "   ".into();
        value.video_id = "  dQw4w9WgXcQ  ".into();
        assert_eq!(display_title(&value), "dQw4w9WgXcQ");

        value.video_id = " ".into();
        assert_eq!(display_title(&value), "Untitled video");

        value.channel = Some("   ".into());
        assert_eq!(display_channel(&value), None);
        value.channel = None;
        assert_eq!(display_channel(&value), None);

        let mut arabic = item("2", "  فيديو  ", Some(" قناة "));
        assert_eq!(display_title(&arabic), "فيديو");
        assert_eq!(display_channel(&arabic), Some("قناة"));
        arabic.title = String::new();
        arabic.video_id = "abcDEF12345".into();
        assert_eq!(display_title(&arabic), "abcDEF12345");
    }

    #[test]
    fn bytes_and_duration_formatting_cover_edge_cases() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1_048_576), "1.0 MB");
        assert_eq!(format_bytes(1_572_864), "1.5 MB");
        assert_eq!(format_bytes(1_073_741_824), "1.0 GB");
        assert!(format_bytes(u64::MAX).ends_with(" GB"));

        let mut value = item("1", "Example", None);
        assert_eq!(display_file_size(&value).as_deref(), Some("20.1 MB"));
        value.file_size_bytes = 0;
        assert_eq!(display_file_size(&value), None);

        assert_eq!(format_video_duration(None), None);
        assert_eq!(format_video_duration(Some(0)).as_deref(), Some("0:00"));
        assert_eq!(format_video_duration(Some(19)).as_deref(), Some("0:19"));
        assert_eq!(format_video_duration(Some(213)).as_deref(), Some("3:33"));
        assert_eq!(
            format_video_duration(Some(3661)).as_deref(),
            Some("1:01:01")
        );
    }

    #[test]
    fn quality_and_format_labels_are_safe_bounded_and_complete() {
        assert_eq!(
            quality_label(Some("best")).as_deref(),
            Some("Best available")
        );
        assert_eq!(quality_label(Some("1080p")).as_deref(), Some("1080p"));
        assert_eq!(quality_label(Some("720p")).as_deref(), Some("720p"));
        assert_eq!(quality_label(Some("480p")).as_deref(), Some("480p"));
        assert_eq!(quality_label(Some("360p")).as_deref(), Some("360p"));
        assert_eq!(
            quality_label(Some("audioM4a")).as_deref(),
            Some("Audio only (M4A)")
        );
        assert_eq!(quality_label(Some("  ")), None);
        assert_eq!(quality_label(None), None);
        assert_eq!(
            quality_label(Some("custom\tquality")).as_deref(),
            Some("customquality")
        );
        assert_eq!(quality_label(Some("/secret/path")), None);
        let long_quality = format!("q{}", "x".repeat(100));
        assert_eq!(
            quality_label(Some(&long_quality)).unwrap().chars().count(),
            MAX_QUALITY_CHARS
        );

        assert_eq!(format_label(Some("mp4")).as_deref(), Some("MP4"));
        assert_eq!(format_label(Some(".m4a")).as_deref(), Some("M4A"));
        assert_eq!(format_label(Some("webm")).as_deref(), Some("WEBM"));
        assert_eq!(format_label(Some("  ")), None);
        assert_eq!(format_label(None), None);
        assert_eq!(format_label(Some("mp4/secret")), None);
    }

    #[test]
    fn playlist_labels_and_status_helpers_cover_all_cases() {
        let mut value = item("1", "Example", None);
        value.playlist_id = Some("PLfetchlyTestSmall01".into());
        value.playlist_index = Some(4);
        assert_eq!(playlist_index_label(Some(4)).as_deref(), Some("#4"));
        assert_eq!(playlist_index_label(None), None);
        assert_eq!(
            playlist_display_label(&value).as_deref(),
            Some("PLfetchlyTestSmall01")
        );
        assert_eq!(
            playlist_badge_label(&value).as_deref(),
            Some("Playlist PLfetchlyTestSmall01 · #4")
        );
        value.playlist_title = Some("  Example Playlist  ".into());
        assert_eq!(
            playlist_display_label(&value).as_deref(),
            Some("Example Playlist")
        );
        assert_eq!(
            playlist_badge_label(&value).as_deref(),
            Some("Playlist Example Playlist · #4")
        );
        value.playlist_title = Some("\u{202E}قائمة\u{0007} تجريبية\u{2028}".into());
        assert_eq!(
            playlist_display_label(&value).as_deref(),
            Some("قائمة تجريبية")
        );
        let long_title = format!("  {}  ", "x".repeat(MAX_PLAYLIST_LABEL_CHARS + 20));
        value.playlist_title = Some(long_title);
        assert_eq!(
            playlist_display_label(&value).unwrap().chars().count(),
            MAX_PLAYLIST_LABEL_CHARS
        );
        value.playlist_title = Some("\u{200F}\u{0000}   ".into());
        assert_eq!(
            playlist_display_label(&value).as_deref(),
            Some("PLfetchlyTestSmall01")
        );
        value.playlist_index = None;
        assert_eq!(
            playlist_badge_label(&value).as_deref(),
            Some("Playlist PLfetchlyTestSmall01")
        );
        value.playlist_id = Some("/secret/playlist".into());
        value.playlist_title = Some("Still hidden".into());
        assert_eq!(playlist_display_label(&value), None);
        assert_eq!(playlist_badge_label(&value), None);
        value.playlist_id = None;
        value.playlist_title = None;
        value.playlist_index = Some(2);
        assert_eq!(playlist_badge_label(&value).as_deref(), Some("#2"));
        value.playlist_index = None;
        assert_eq!(playlist_badge_label(&value), None);

        assert_eq!(status_label(LibraryItemStatus::Available), "Available");
        assert_eq!(status_label(LibraryItemStatus::Missing), "Missing");
        assert_eq!(status_wire(LibraryItemStatus::Available), "available");
        assert_eq!(status_wire(LibraryItemStatus::Missing), "missing");
        assert!(!is_missing(&value));
        value.status = LibraryItemStatus::Missing;
        assert!(is_missing(&value));
    }

    #[test]
    fn download_date_label_parses_utc_iso8601_and_never_panics() {
        assert_eq!(
            download_date_label("2026-12-21T00:00:00Z").as_deref(),
            Some("Dec 21, 2026 · 00:00 UTC")
        );
        assert_eq!(
            download_date_label("2026-01-05T14:05:09.123Z").as_deref(),
            Some("Jan 5, 2026 · 14:05 UTC")
        );
        assert_eq!(
            download_date_label("2026-12-21").as_deref(),
            Some("Dec 21, 2026")
        );
        assert_eq!(
            download_date_label("2026-12-21T14:05:09+00:00").as_deref(),
            Some("Dec 21, 2026 · 14:05 UTC")
        );
        // Invalid time falls back to date only.
        assert_eq!(
            download_date_label("2026-12-21T25:99:00Z").as_deref(),
            Some("Dec 21, 2026")
        );
        for invalid in [
            "",
            "   ",
            "not-a-date",
            "2026-13-40T00:00:00Z",
            "2026-12-21T",
            "21-12-2026",
        ] {
            assert_eq!(download_date_label(invalid), None, "input: {invalid:?}");
        }
        assert_eq!(download_date_label("\u{0}\u{1}"), None);
    }

    #[test]
    fn delete_dialog_copy_distinguishes_available_and_missing_items() {
        let available = item("1", "  Example video  ", Some("Channel"));
        let copy = delete_dialog_copy(&available);
        assert_eq!(copy.item_title, "Example video");
        assert!(!copy.is_missing);
        assert_eq!(copy.confirm_label, "Delete permanently");
        assert_eq!(copy.cancel_label, "Cancel");
        assert!(copy.delete_file);
        assert!(copy.description.contains("permanently deletes"));
        assert!(copy.description.contains("can't be undone"));
        assert!(copy.description.contains("removes it from your library"));
        assert!(!copy.description.contains("/secret"));
        assert!(!copy.title.contains("/secret"));

        let mut missing = available.clone();
        missing.status = LibraryItemStatus::Missing;
        let copy = delete_dialog_copy(&missing);
        assert!(copy.is_missing);
        assert_eq!(copy.confirm_label, "Remove record");
        assert!(copy.delete_file);
        assert!(copy.description.contains("already missing"));
        assert!(copy.description.contains("only removes the library record"));
        assert!(!copy.description.contains("permanently deletes"));

        let mut untitled = available;
        untitled.title = String::new();
        untitled.video_id = String::new();
        assert_eq!(delete_dialog_copy(&untitled).item_title, "Untitled video");
    }

    #[test]
    fn pending_actions_track_reveal_and_delete_per_item() {
        let mut pending = PendingActions::new();
        assert!(!pending.has_any());
        assert!(!pending.begin_play(""));
        assert!(!pending.begin_reveal(""));
        assert!(!pending.begin_delete(""));

        assert!(pending.begin_play("p"));
        assert!(pending.is_play_pending("p"));
        assert!(pending.is_any_pending("p"));
        assert!(pending.has_any());
        assert!(!pending.begin_play("p"), "duplicate play rejected");
        assert!(
            !pending.begin_reveal("p"),
            "reveal blocked while play pending"
        );
        assert!(pending.finish_play("p"));
        assert!(!pending.finish_play("p"));
        assert!(!pending.has_any());

        assert!(pending.begin_reveal("a"));
        assert!(pending.is_reveal_pending("a"));
        assert!(pending.is_any_pending("a"));
        assert!(pending.has_any());
        assert!(!pending.begin_reveal("a"), "duplicate reveal rejected");
        assert!(
            !pending.begin_delete("a"),
            "delete blocked while reveal pending"
        );
        assert!(!pending.is_any_pending("b"));
        assert!(pending.begin_delete("b"));
        assert!(pending.is_delete_pending("b"));
        assert!(pending.finish_reveal("a"));
        assert!(!pending.finish_reveal("a"));
        assert!(!pending.is_any_pending("a"));
        assert!(pending.finish_delete("b"));
        assert!(!pending.has_any());
        assert!(!pending.finish_delete("b"));
    }

    #[test]
    fn refresh_state_coalesces_completion_reloads_and_ignores_stale_responses() {
        let mut state = RefreshState::new();
        assert!(!state.is_in_flight());
        assert_eq!(state.finish(0), RefreshFinish::Stale);

        let first = state.start();
        assert!(state.is_current(first));
        assert_eq!(state.finish(first + 99), RefreshFinish::Stale);
        assert!(state.is_current(first));

        // Completion events during an in-flight fetch coalesce into one reload.
        assert_eq!(state.request_completion_reload(), RefreshStart::Coalesced);
        assert_eq!(state.request_completion_reload(), RefreshStart::Coalesced);
        assert_eq!(
            state.finish(first),
            RefreshFinish::AppliedAndReload(first + 1)
        );
        assert!(state.is_current(first + 1));
        assert!(!state.is_current(first));
        assert_eq!(state.finish(first), RefreshFinish::Stale);
        // No repeated follow-up reload after the queued one ran.
        assert_eq!(state.finish(first + 1), RefreshFinish::Applied);
        assert!(!state.is_in_flight());

        // Idle completion event starts a fresh generation directly.
        assert_eq!(
            state.request_completion_reload(),
            RefreshStart::Started(first + 2)
        );
        assert!(state.is_current(first + 2));

        // A manual start supersedes the in-flight request and clears queued
        // reloads because the new fetch already observes current data.
        assert_eq!(state.request_completion_reload(), RefreshStart::Coalesced);
        let manual = state.start();
        assert_eq!(manual, first + 3);
        assert!(!state.is_current(first + 2));
        assert_eq!(state.finish(first + 2), RefreshFinish::Stale);
        assert_eq!(state.finish(manual), RefreshFinish::Applied);
        assert!(!state.is_in_flight());
    }

    #[test]
    fn display_helpers_never_expose_file_paths() {
        let mut value = item("1", "Safe title", Some("Safe channel"));
        value.file_path = "/secret/downloads/Private [dQw4w9WgXcQ].mp4".into();
        value.playlist_id = Some("PLfetchlyTestSmall01".into());
        value.playlist_title = Some("Safe playlist".into());
        value.playlist_index = Some(1);

        let outputs = vec![
            display_title(&value).to_owned(),
            display_channel(&value).unwrap().to_owned(),
            display_file_size(&value).unwrap(),
            format_video_duration(value.duration_seconds).unwrap(),
            quality_label(value.quality.as_deref()).unwrap(),
            format_label(value.format.as_deref()).unwrap(),
            playlist_badge_label(&value).unwrap(),
            playlist_display_label(&value).unwrap(),
            playlist_index_label(value.playlist_index).unwrap(),
            download_date_label(&value.downloaded_at).unwrap(),
            delete_dialog_copy(&value).description.to_owned(),
            delete_dialog_copy(&value).item_title,
        ];
        for output in outputs {
            assert!(!output.contains("/secret"), "leaked path in {output:?}");
            assert!(
                !output.contains("Private ["),
                "leaked file path in {output:?}"
            );
        }
        let filtered = filter_items(&[value], "title", None);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, "1");
    }
    #[test]
    fn library_formatting_and_copy_are_locale_aware() {
        let item = sample_items().remove(0);
        assert_eq!(format_bytes_in(Language::Ar, 1536), "1.5 ك.ب");
        assert_eq!(count_label_in(Language::Ar, 3, 2, true), "عرض 2 من 3 عناصر");
        assert_eq!(
            download_date_label_in(Language::Ar, "2026-12-21T14:05:00Z").as_deref(),
            Some("21 ديسمبر 2026 · 14:05 UTC")
        );
        assert_eq!(
            display_title_in(
                &LibraryItem {
                    title: "   ".into(),
                    video_id: "  ".into(),
                    ..item.clone()
                },
                Language::Ar
            ),
            t(Language::Ar, MessageKey::UntitledVideo)
        );
        assert_eq!(
            quality_label_in(Language::Ar, Some("best")).as_deref(),
            Some(t(Language::Ar, MessageKey::QualityLabelBest))
        );
        assert_eq!(
            status_label_in(Language::Ar, LibraryItemStatus::Missing),
            t(Language::Ar, MessageKey::LibraryStatusMissing)
        );
        let copy = delete_dialog_copy_in(Language::Ar, &item);
        assert!(copy.description.contains("حذف"));
        assert_eq!(copy.cancel_label, t(Language::Ar, MessageKey::CommonCancel));
    }

    #[test]
    fn filter_item_ids_matches_filter_items_without_cloning_items() {
        let items = sample_items();
        assert_eq!(filter_item_ids(&items, "", None), vec!["4", "3", "2", "1"]);
        assert_eq!(filter_item_ids(&items, "EXAMPLE", None), vec!["1"]);
        assert_eq!(
            filter_item_ids(&items, "channel", Some("PLfetchlyTestSmall01")),
            vec!["2", "1"]
        );
        assert_eq!(filter_item_ids(&items, "تجريبي", None), vec!["4"]);
        assert!(filter_item_ids(&items, "/secret", None).is_empty());
        // ASCII folding matches the original Unicode-preserving behavior.
        assert_eq!(
            filter_item_ids(&items, "قناة", Some("PLfetchlyTestSecond2")),
            vec!["4"]
        );
    }

    #[test]
    fn library_chunk_window_helpers_handle_incremental_paging() {
        assert_eq!(LIBRARY_ITEM_CHUNK_SIZE, 50);
        assert_eq!(library_visible_window(250, LIBRARY_ITEM_CHUNK_SIZE), 0..50);
        let next = library_next_chunk_count(250, 50);
        assert_eq!(next, 100);
        assert_eq!(library_visible_window(250, next), 0..100);
        assert_eq!(library_remaining_items(250, 50), 200);
        let final_count = library_next_chunk_count(250, 200);
        assert_eq!(final_count, 250);
        assert_eq!(library_visible_window(250, final_count), 0..250);
        assert_eq!(library_remaining_items(250, final_count), 0);
        assert_eq!(library_next_chunk_count(250, final_count), 250);
        // Small/empty lists clamp to the actual item count.
        assert_eq!(library_visible_window(10, 50), 0..10);
        assert_eq!(library_next_chunk_count(10, 50), 10);
        assert_eq!(library_remaining_items(10, 50), 0);
        assert_eq!(library_visible_window(0, 50), 0..0);
        assert_eq!(clamped_library_visible_count(10, 99), 10);
    }
}
