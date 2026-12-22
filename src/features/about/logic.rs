//! Pure helpers for the About page (T-605): localized keyboard shortcut rows
//! from T-603 metadata and the allowlisted documentation link list.
//!
//! Everything here is free of DOM/async dependencies so localization coverage
//! and metadata mapping can be unit-tested on the host toolchain.

#![allow(dead_code)]

use fetchly_shared::Language;

use crate::features::player::shortcuts::{PLAYER_SHORTCUTS, PlayerShortcutInfo, ShortcutScope};
use crate::i18n::{MessageKey, t};
use crate::ipc::DocumentationId;

/// Localized presentation of one T-603 player keyboard shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutRow {
    /// Stable shortcut identifier from [`PlayerShortcutInfo::id`].
    pub id: &'static str,
    /// Localized key name (for example "Space" / "مسافة").
    pub key_label: &'static str,
    /// Localized action title.
    pub title: &'static str,
    /// Localized concise description.
    pub description: &'static str,
    /// Localized scope label (`Watch and Library`, etc.).
    pub scope_label: &'static str,
}

/// One allowlisted local documentation entry shown on the About page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocLink {
    /// Allowlisted document identifier sent to `open_document`.
    pub id: DocumentationId,
    /// Localized title key.
    pub title_key: MessageKey,
    /// Localized short description key.
    pub description_key: MessageKey,
}

/// Every documentation button in display order, matching
/// [`DocumentationId::ALL`].
pub const DOC_LINKS: [DocLink; 5] = [
    DocLink {
        id: DocumentationId::UserGuide,
        title_key: MessageKey::AboutDocUserGuide,
        description_key: MessageKey::AboutDocUserGuideDescription,
    },
    DocLink {
        id: DocumentationId::UsagePolicy,
        title_key: MessageKey::AboutDocUsagePolicy,
        description_key: MessageKey::AboutDocUsagePolicyDescription,
    },
    DocLink {
        id: DocumentationId::ThirdPartyLicenses,
        title_key: MessageKey::AboutDocThirdPartyLicenses,
        description_key: MessageKey::AboutDocThirdPartyLicensesDescription,
    },
    DocLink {
        id: DocumentationId::EngineSetup,
        title_key: MessageKey::AboutDocEngineSetup,
        description_key: MessageKey::AboutDocEngineSetupDescription,
    },
    DocLink {
        id: DocumentationId::KeyboardShortcuts,
        title_key: MessageKey::AboutDocKeyboardShortcuts,
        description_key: MessageKey::AboutDocKeyboardShortcutsDescription,
    },
];

fn scope_label_in(scope: ShortcutScope, language: Language) -> &'static str {
    let key = match scope {
        ShortcutScope::Watch => MessageKey::AboutShortcutScopeWatch,
        ShortcutScope::Library => MessageKey::AboutShortcutScopeLibrary,
        ShortcutScope::Both => MessageKey::AboutShortcutScopeBoth,
    };
    t(language, key)
}

/// Maps one T-603 shortcut metadata entry to localized display fields.
///
/// Known stable IDs are localized through the dictionary; an unknown future
/// shortcut falls back to the metadata's English `key`/`label`/`description`
/// without panicking or returning empty strings.
pub fn shortcut_row_in(shortcut: &PlayerShortcutInfo, language: Language) -> ShortcutRow {
    let (key_label, title, description) = match shortcut.id {
        "play_pause" => (
            t(language, MessageKey::AboutShortcutKeySpace),
            t(language, MessageKey::AboutShortcutPlayPauseTitle),
            t(language, MessageKey::AboutShortcutPlayPauseDescription),
        ),
        "seek_back" => (
            t(language, MessageKey::AboutShortcutKeyArrowLeft),
            t(language, MessageKey::AboutShortcutSeekBackTitle),
            t(language, MessageKey::AboutShortcutSeekBackDescription),
        ),
        "seek_forward" => (
            t(language, MessageKey::AboutShortcutKeyArrowRight),
            t(language, MessageKey::AboutShortcutSeekForwardTitle),
            t(language, MessageKey::AboutShortcutSeekForwardDescription),
        ),
        "mute" => (
            t(language, MessageKey::AboutShortcutKeyM),
            t(language, MessageKey::AboutShortcutMuteTitle),
            t(language, MessageKey::AboutShortcutMuteDescription),
        ),
        _ => (shortcut.key, shortcut.label, shortcut.description),
    };
    ShortcutRow {
        id: shortcut.id,
        key_label,
        title,
        description,
        scope_label: scope_label_in(shortcut.scope, language),
    }
}

/// Localized shortcut rows for every T-603 [`PLAYER_SHORTCUTS`] entry, in
/// metadata order.
pub fn shortcut_rows_in(language: Language) -> Vec<ShortcutRow> {
    PLAYER_SHORTCUTS
        .iter()
        .map(|shortcut| shortcut_row_in(shortcut, language))
        .collect()
}

/// Localized documentation title for one allowlisted document.
pub fn doc_title_in(language: Language, doc_id: DocumentationId) -> &'static str {
    DOC_LINKS
        .iter()
        .find(|link| link.id == doc_id)
        .map(|link| t(language, link.title_key))
        .unwrap_or_default()
}

/// Localized documentation description for one allowlisted document.
pub fn doc_description_in(language: Language, doc_id: DocumentationId) -> &'static str {
    DOC_LINKS
        .iter()
        .find(|link| link.id == doc_id)
        .map(|link| t(language, link.description_key))
        .unwrap_or_default()
}

/// Localized status text for the clipboard copy outcome.
pub const fn copy_status_key(copied: bool) -> MessageKey {
    if copied {
        MessageKey::AboutDiagnosticsCopied
    } else {
        MessageKey::AboutDiagnosticsCopyFailed
    }
}

/// Localized error title for a failed logs-folder or document open action.
pub const fn open_action_error_title(is_logs: bool) -> MessageKey {
    if is_logs {
        MessageKey::AboutLogsFolderFailedTitle
    } else {
        MessageKey::AboutDocOpenFailedTitle
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::Language;

    use super::*;
    use crate::features::player::shortcuts::{ShortcutAction, ShortcutScope};
    use crate::i18n::t;

    fn contains_arabic(text: &str) -> bool {
        text.chars()
            .any(|ch| ('\u{0600}'..='\u{06FF}').contains(&ch))
    }

    #[test]
    fn every_player_shortcut_has_localized_key_title_description_and_scope() {
        let rows_en = shortcut_rows_in(Language::En);
        let rows_ar = shortcut_rows_in(Language::Ar);
        assert_eq!(rows_en.len(), PLAYER_SHORTCUTS.len());
        assert_eq!(rows_ar.len(), PLAYER_SHORTCUTS.len());
        assert_eq!(
            rows_en.iter().map(|row| row.id).collect::<Vec<_>>(),
            vec!["play_pause", "seek_back", "seek_forward", "mute"]
        );
        for (info, (en, ar)) in PLAYER_SHORTCUTS
            .iter()
            .zip(rows_en.iter().zip(rows_ar.iter()))
        {
            assert_eq!(en.id, info.id);
            assert_eq!(ar.id, info.id);
            for value in [en.key_label, en.title, en.description, en.scope_label] {
                assert!(!value.trim().is_empty(), "empty EN for {}", info.id);
                assert!(!contains_arabic(value), "Arabic in EN for {}", info.id);
            }
            for value in [ar.key_label, ar.title, ar.description, ar.scope_label] {
                assert!(!value.trim().is_empty(), "empty AR for {}", info.id);
                assert!(contains_arabic(value), "missing Arabic for {}", info.id);
            }
            assert_ne!(en.key_label, ar.key_label, "key for {}", info.id);
            assert_ne!(en.title, ar.title, "title for {}", info.id);
            assert_ne!(en.description, ar.description, "desc for {}", info.id);
            assert_ne!(en.scope_label, ar.scope_label, "scope for {}", info.id);
            assert!(info.scope.applies_to_watch());
            assert!(info.scope.applies_to_library());
            assert_eq!(
                en.scope_label,
                t(Language::En, MessageKey::AboutShortcutScopeBoth)
            );
            assert_eq!(
                ar.scope_label,
                t(Language::Ar, MessageKey::AboutShortcutScopeBoth)
            );
        }
        assert_eq!(rows_en[0].key_label, "Space");
        assert_eq!(rows_en[1].key_label, "Left arrow");
        assert_eq!(rows_en[2].key_label, "Right arrow");
        assert_eq!(rows_en[3].key_label, "M");
    }

    #[test]
    fn shortcut_scope_and_unknown_id_fallbacks_are_safe() {
        let base = PlayerShortcutInfo {
            id: "custom_future_shortcut",
            scope: ShortcutScope::Watch,
            key: "K",
            label: "Future action",
            description: "Future description.",
            action: ShortcutAction::TogglePlay,
        };
        let row = shortcut_row_in(&base, Language::Ar);
        assert_eq!(row.id, "custom_future_shortcut");
        assert_eq!(row.key_label, "K");
        assert_eq!(row.title, "Future action");
        assert_eq!(row.description, "Future description.");
        assert_eq!(
            row.scope_label,
            t(Language::Ar, MessageKey::AboutShortcutScopeWatch)
        );

        let library_only = PlayerShortcutInfo {
            id: "custom_library",
            scope: ShortcutScope::Library,
            ..base
        };
        assert_eq!(
            shortcut_row_in(&library_only, Language::En).scope_label,
            t(Language::En, MessageKey::AboutShortcutScopeLibrary)
        );
    }

    #[test]
    fn documentation_links_cover_every_allowlisted_document_once_with_localized_copy() {
        let ids: Vec<DocumentationId> = DOC_LINKS.iter().map(|link| link.id).collect();
        assert_eq!(ids, DocumentationId::ALL.to_vec());
        for doc_id in DocumentationId::ALL {
            assert_eq!(
                DOC_LINKS.iter().filter(|link| link.id == doc_id).count(),
                1,
                "duplicate doc link for {doc_id:?}"
            );
            for language in [Language::En, Language::Ar] {
                let title = doc_title_in(language, doc_id);
                let description = doc_description_in(language, doc_id);
                assert!(!title.trim().is_empty());
                assert!(!description.trim().is_empty());
                if language == Language::Ar {
                    assert!(contains_arabic(title), "AR title {doc_id:?}");
                    assert!(contains_arabic(description), "AR description {doc_id:?}");
                } else {
                    assert!(!contains_arabic(title), "EN title {doc_id:?}");
                    assert!(!contains_arabic(description), "EN description {doc_id:?}");
                }
            }
            assert_ne!(
                doc_title_in(Language::En, doc_id),
                doc_title_in(Language::Ar, doc_id)
            );
            assert_ne!(
                doc_description_in(Language::En, doc_id),
                doc_description_in(Language::Ar, doc_id)
            );
        }
    }

    #[test]
    fn status_and_error_key_selectors_are_localized() {
        assert_eq!(copy_status_key(true), MessageKey::AboutDiagnosticsCopied);
        assert_eq!(
            copy_status_key(false),
            MessageKey::AboutDiagnosticsCopyFailed
        );
        assert_eq!(
            open_action_error_title(true),
            MessageKey::AboutLogsFolderFailedTitle
        );
        assert_eq!(
            open_action_error_title(false),
            MessageKey::AboutDocOpenFailedTitle
        );
        for (language, key) in [
            (Language::En, MessageKey::AboutDiagnosticsCopied),
            (Language::Ar, MessageKey::AboutDiagnosticsCopied),
            (Language::En, MessageKey::AboutDiagnosticsCopyFailed),
            (Language::Ar, MessageKey::AboutDiagnosticsCopyFailed),
            (Language::En, MessageKey::AboutLogsFolderFailedTitle),
            (Language::Ar, MessageKey::AboutLogsFolderFailedTitle),
            (Language::En, MessageKey::AboutDocOpenFailedTitle),
            (Language::Ar, MessageKey::AboutDocOpenFailedTitle),
        ] {
            assert!(!t(language, key).trim().is_empty());
        }
    }
}
