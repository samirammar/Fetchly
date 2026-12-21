//! Localization foundation (T-106) and initial UI error catalog (T-405).
//!
//! The full Arabic/English dictionary for every UI string arrives in T-602.
//! T-405 prepares the error-message catalog here so downloads, watch,
//! playlist, dialogs, settings banners, and the shared error display component
//! show a clear message and suggested action for every stable shared
//! [`ErrorCode`], in both English and Arabic, using the shared message/action
//! keys (`ErrorCode::message_key` / `ErrorCode::suggested_action_key`).
//!
//! DOM helpers (`lang`/`dir` attributes) are applied in the WASM build, so
//! native builds allow unused items in this module.

#![allow(dead_code)]

use fetchly_shared::{ErrorCode, Language};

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

const fn pick(language: Language, en: &'static str, ar: &'static str) -> &'static str {
    match language {
        Language::En => en,
        Language::Ar => ar,
    }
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
    match code {
        ErrorCode::InvalidInput => pick(language, "The request isn't valid.", "الطلب غير صالح."),
        ErrorCode::InvalidUrl => pick(
            language,
            "That link isn't a supported YouTube URL.",
            "هذا الرابط ليس رابط يوتيوب مدعومًا.",
        ),
        ErrorCode::NotFound => pick(
            language,
            "This item wasn't found.",
            "لم يتم العثور على هذا العنصر.",
        ),
        ErrorCode::VideoUnavailable => pick(
            language,
            "This video is unavailable.",
            "هذا الفيديو غير متاح.",
        ),
        ErrorCode::VideoPrivate => pick(language, "This video is private.", "هذا الفيديو خاص."),
        ErrorCode::VideoDeleted => pick(language, "This video was deleted.", "تم حذف هذا الفيديو."),
        ErrorCode::GeoBlocked => pick(
            language,
            "This video isn't available in your region.",
            "هذا الفيديو غير متاح في منطقتك.",
        ),
        ErrorCode::LiveUnsupported => pick(
            language,
            "Live streams can't be downloaded in v1.",
            "لا يمكن تنزيل البث المباشر في هذا الإصدار.",
        ),
        ErrorCode::PlaylistEmpty => pick(
            language,
            "This playlist has no entries.",
            "لا تحتوي قائمة التشغيل هذه على أي عناصر.",
        ),
        ErrorCode::PlaylistUnavailable => pick(
            language,
            "This playlist isn't available.",
            "قائمة التشغيل هذه غير متاحة.",
        ),
        ErrorCode::Network => pick(
            language,
            "Couldn't reach YouTube.",
            "تعذّر الوصول إلى يوتيوب.",
        ),
        ErrorCode::EngineTimeout => pick(
            language,
            "The download took too long.",
            "استغرق التنزيل وقتًا طويلًا.",
        ),
        ErrorCode::Canceled => pick(language, "The request was canceled.", "تم إلغاء الطلب."),
        ErrorCode::EngineNotInstalled => pick(
            language,
            "yt-dlp isn't installed or configured.",
            "yt-dlp غير مثبّت أو غير مُهيّأ.",
        ),
        ErrorCode::FfmpegNotInstalled => pick(
            language,
            "FFmpeg isn't installed or configured.",
            "FFmpeg غير مثبّت أو غير مُهيّأ.",
        ),
        ErrorCode::EngineNotExecutable => pick(
            language,
            "The download engine couldn't be run.",
            "تعذّر تشغيل محرك التنزيل.",
        ),
        ErrorCode::EngineProcessFailed => pick(
            language,
            "The download engine stopped unexpectedly.",
            "توقف محرك التنزيل بشكل غير متوقع.",
        ),
        ErrorCode::EngineParseError => pick(
            language,
            "The engine output couldn't be read.",
            "تعذّرت قراءة مخرجات المحرك.",
        ),
        ErrorCode::EngineIoError => pick(
            language,
            "The download engine couldn't be started.",
            "تعذّر بدء محرك التنزيل.",
        ),
        ErrorCode::YoutubeSignInRequired => pick(
            language,
            "YouTube requires sign-in or a bot check for this video.",
            "يتطلب يوتيوب تسجيل الدخول أو التحقق من أنك لست روبوتًا لهذا الفيديو.",
        ),
        ErrorCode::DiskFull => pick(
            language,
            "There isn't enough disk space.",
            "لا توجد مساحة كافية على القرص.",
        ),
        ErrorCode::PermissionDenied => pick(
            language,
            "Access to the file or folder was denied.",
            "تم رفض الوصول إلى الملف أو المجلد.",
        ),
        ErrorCode::FileExists => pick(
            language,
            "A file with that name already exists.",
            "يوجد ملف بهذا الاسم بالفعل.",
        ),
        ErrorCode::PathOutsideRoot => pick(
            language,
            "The destination path isn't allowed.",
            "مسار الوجهة غير مسموح به.",
        ),
        ErrorCode::DuplicateDownload => pick(
            language,
            "This video is already downloading or saved.",
            "هذا الفيديو قيد التنزيل أو محفوظ بالفعل.",
        ),
        ErrorCode::InvalidStateTransition => pick(
            language,
            "That action isn't allowed for this job.",
            "هذا الإجراء غير مسموح به لهذه المهمة.",
        ),
        ErrorCode::DatabaseError => pick(
            language,
            "The download list couldn't be updated.",
            "تعذّر تحديث قائمة التنزيلات.",
        ),
        ErrorCode::SettingsInvalid => pick(
            language,
            "The settings aren't valid.",
            "الإعدادات غير صالحة.",
        ),
        ErrorCode::Internal => pick(language, "Something went wrong.", "حدث خطأ ما."),
    }
}

/// Localized suggested next action for a shared error code.
pub const fn error_action(code: ErrorCode, language: Language) -> &'static str {
    match code {
        ErrorCode::InvalidInput
        | ErrorCode::InvalidUrl
        | ErrorCode::PathOutsideRoot
        | ErrorCode::SettingsInvalid => pick(
            language,
            "Check the entered details or settings and try again.",
            "تحقق من البيانات المُدخلة أو الإعدادات وحاول مرة أخرى.",
        ),
        ErrorCode::NotFound | ErrorCode::InvalidStateTransition => pick(
            language,
            "Refresh the download list and try again.",
            "حدّث قائمة التنزيلات وحاول مرة أخرى.",
        ),
        ErrorCode::VideoUnavailable
        | ErrorCode::VideoPrivate
        | ErrorCode::VideoDeleted
        | ErrorCode::GeoBlocked
        | ErrorCode::PlaylistEmpty
        | ErrorCode::PlaylistUnavailable => pick(
            language,
            "Try another public video or playlist. Fetchly doesn't support signing in or bypassing restrictions.",
            "جرّب فيديو أو قائمة تشغيل عامة أخرى. لا يدعم Fetchly تسجيل الدخول أو تجاوز القيود.",
        ),
        ErrorCode::LiveUnsupported => pick(
            language,
            "You can still watch live streams in the player. Try again after the broadcast ends.",
            "يمكنك مشاهدة البث المباشر في المشغّل. حاول مرة أخرى بعد انتهاء البث.",
        ),
        ErrorCode::Network => pick(
            language,
            "Check your internet connection and try again.",
            "تحقق من اتصالك بالإنترنت وحاول مرة أخرى.",
        ),
        ErrorCode::EngineTimeout
        | ErrorCode::Canceled
        | ErrorCode::EngineProcessFailed
        | ErrorCode::EngineParseError
        | ErrorCode::EngineIoError
        | ErrorCode::DatabaseError
        | ErrorCode::Internal => pick(language, "Try again.", "حاول مرة أخرى."),
        ErrorCode::EngineNotInstalled
        | ErrorCode::FfmpegNotInstalled
        | ErrorCode::EngineNotExecutable => pick(
            language,
            "Open Settings to install or configure yt-dlp or FFmpeg. For video downloads without FFmpeg, you can also choose Audio only (M4A).",
            "افتح الإعدادات لتثبيت yt-dlp أو FFmpeg أو ضبطهما. لتنزيل الفيديو بدون FFmpeg يمكنك أيضًا اختيار صوت فقط (M4A).",
        ),
        ErrorCode::YoutubeSignInRequired => pick(
            language,
            "Signing in or bypassing restrictions isn't supported. Try again later with public content.",
            "تسجيل الدخول أو تجاوز القيود غير مدعوم. حاول مرة أخرى لاحقًا مع محتوى عام.",
        ),
        ErrorCode::DiskFull => pick(
            language,
            "Free up disk space and try again.",
            "فرّغ مساحة على القرص وحاول مرة أخرى.",
        ),
        ErrorCode::PermissionDenied => pick(
            language,
            "Check folder permissions and try again.",
            "تحقق من أذونات المجلد وحاول مرة أخرى.",
        ),
        ErrorCode::FileExists => pick(
            language,
            "Choose a different destination in Settings and try again.",
            "اختر وجهة مختلفة في الإعدادات ثم حاول مرة أخرى.",
        ),
        ErrorCode::DuplicateDownload => pick(
            language,
            "Open Downloads to see its progress.",
            "افتح التنزيلات لعرض التقدم.",
        ),
    }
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
    pick(language, "The download failed.", "فشل التنزيل.")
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
}
