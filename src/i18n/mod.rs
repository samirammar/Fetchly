//! Localization foundation (T-106).
//!
//! The full Arabic/English dictionary and translation helpers arrive in T-602.
//! This module only maps the shared `Language` setting to the document
//! attributes required by the shell and RTL foundation; those DOM helpers are
//! applied in the WASM build, so native builds allow unused items here.

#![allow(dead_code)]

use fetchly_shared::Language;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_is_rtl_and_english_is_ltr() {
        assert_eq!(direction_for(Language::Ar), Direction::Rtl);
        assert_eq!(direction_for(Language::Ar).as_str(), "rtl");
        assert_eq!(lang_code(Language::Ar), "ar");

        assert_eq!(direction_for(Language::En), Direction::Ltr);
        assert_eq!(direction_for(Language::En).as_str(), "ltr");
        assert_eq!(lang_code(Language::En), "en");
    }
}
