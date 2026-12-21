//! Pure per-job temporary artifact naming rules (T-404).
//!
//! The manager persists job-owned partial artifact file names (relative to the
//! job's destination directory) so cancel, failure, retry, and completion
//! cleanup can remove exactly the files belonging to one job. This module holds
//! the dependency-free validation and classification rules; filesystem
//! containment checks live in `services::download_artifacts` and persistence in
//! `repositories::downloads`.
//!
//! # Artifact kinds
//!
//! - `partial`: an in-progress download file such as `<stem>.mp4.part`.
//! - `fragment`: a per-format/fragment temporary file such as
//!   `<stem>.f137.mp4.part` or `<stem>.mp4.part-Frag1`.
//! - `metadata`: a yt-dlp sidecar such as `<stem>.mp4.ytdl`.
//!
//! Completed output files (`.mp4`, `.m4a`, ...) are never classified as
//! artifacts and are never tracked for cleanup. Names are always single path
//! components; traversal (`..`), absolute paths, separators, control
//! characters, and Windows-forbidden file-name characters are rejected.

/// Maximum accepted UTF-8 byte length for a tracked artifact file name.
pub const MAX_ARTIFACT_FILE_NAME_BYTES: usize = 255;

/// Kind of job-owned temporary artifact tracked for safe cleanup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtifactKind {
    /// In-progress download data (`*.part`).
    Partial,
    /// Per-format fragment or fragment suffix (`.f<digits>.*.part`,
    /// `*.part-Frag*`).
    Fragment,
    /// Engine sidecar metadata (`*.ytdl`).
    Metadata,
}

impl ArtifactKind {
    /// All kinds in deterministic order.
    pub const ALL: [Self; 3] = [Self::Partial, Self::Fragment, Self::Metadata];

    /// Stable snake_case value persisted in SQLite and used in logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Partial => "partial",
            Self::Fragment => "fragment",
            Self::Metadata => "metadata",
        }
    }

    /// Parses a persisted kind value.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "partial" => Some(Self::Partial),
            "fragment" => Some(Self::Fragment),
            "metadata" => Some(Self::Metadata),
            _ => None,
        }
    }
}

impl std::fmt::Display for ArtifactKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Static validation failures for tracked artifact file names.
///
/// `Display` and [`Self::reason`] are static and never echo the rejected name,
/// so they are safe for `ApiError` details and sanitized logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ArtifactNameError {
    /// Artifact file name is empty.
    #[error("artifact file name must not be empty")]
    Empty,
    /// Artifact file name exceeds [`MAX_ARTIFACT_FILE_NAME_BYTES`].
    #[error("artifact file name is too long")]
    TooLong,
    /// Artifact file name contains a path separator.
    #[error("artifact file name must be a single path component")]
    PathSeparator,
    /// Artifact file name is `.` or `..`.
    #[error("artifact file name must not be a current or parent directory reference")]
    ParentReference,
    /// Artifact file name contains a control character.
    #[error("artifact file name must not contain control characters")]
    ControlCharacter,
    /// Artifact file name has leading or trailing whitespace.
    #[error("artifact file name must not have leading or trailing whitespace")]
    SurroundingWhitespace,
    /// Artifact file name contains a character unsafe on Windows/Linux.
    #[error("artifact file name contains a forbidden file-name character")]
    ForbiddenCharacter,
}

impl ArtifactNameError {
    /// Stable static reason phrase for database errors/safe details.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::Empty => "artifact file name must not be empty",
            Self::TooLong => "artifact file name is too long",
            Self::PathSeparator => "artifact file name must be a single path component",
            Self::ParentReference => {
                "artifact file name must not be a current or parent directory reference"
            }
            Self::ControlCharacter => "artifact file name must not contain control characters",
            Self::SurroundingWhitespace => {
                "artifact file name must not have leading or trailing whitespace"
            }
            Self::ForbiddenCharacter => {
                "artifact file name contains a forbidden file-name character"
            }
        }
    }
}

/// Validates a tracked artifact file name as a safe single path component.
///
/// Accepts Unicode names produced by the core sanitizer (Arabic, emoji,
/// spaces, dots inside the name) and rejects empty/overlong names, path
/// separators, `.`/`..`, control characters, surrounding whitespace, and the
/// Windows-forbidden characters `< > : " | ? *`.
pub fn validate_artifact_file_name(name: &str) -> Result<(), ArtifactNameError> {
    if name.is_empty() {
        return Err(ArtifactNameError::Empty);
    }
    if name.len() > MAX_ARTIFACT_FILE_NAME_BYTES {
        return Err(ArtifactNameError::TooLong);
    }
    if name == "." || name == ".." {
        return Err(ArtifactNameError::ParentReference);
    }
    if name.contains('/') || name.contains('\\') {
        return Err(ArtifactNameError::PathSeparator);
    }
    if name.chars().any(char::is_control) {
        return Err(ArtifactNameError::ControlCharacter);
    }
    if name.trim() != name {
        return Err(ArtifactNameError::SurroundingWhitespace);
    }
    if name
        .chars()
        .any(|ch| matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(ArtifactNameError::ForbiddenCharacter);
    }
    Ok(())
}

/// Classifies a file name as a job-owned temporary artifact when it belongs to
/// `video_id` (or matches the job's planned `predicted_stem`) and has a known
/// temporary suffix.
///
/// Ownership is proven by either the `[<video_id>]` marker present in every
/// core-managed output template or the persisted planned stem prefix. Only
/// `.part`, fragment (`.f<digits>.*.part` / `.part-Frag*`), and `.ytdl` names
/// classify; final output files and unrelated user files return `None`.
pub fn classify_job_artifact_name(
    name: &str,
    video_id: &str,
    predicted_stem: Option<&str>,
) -> Option<ArtifactKind> {
    if validate_artifact_file_name(name).is_err() {
        return None;
    }
    let lower = name.to_lowercase();
    let marker = format!("[{video_id}]");
    let owned_by_marker = name.contains(&marker);
    let owned_by_stem = predicted_stem.is_some_and(|stem| {
        let stem_lower = stem.to_lowercase();
        lower
            .strip_prefix(&stem_lower)
            .is_some_and(|rest| rest.starts_with('.'))
    });
    if !owned_by_marker && !owned_by_stem {
        return None;
    }

    if lower.contains(".part-frag") {
        return Some(ArtifactKind::Fragment);
    }
    if lower.ends_with(".part") {
        if contains_fragment_marker(&lower) {
            return Some(ArtifactKind::Fragment);
        }
        return Some(ArtifactKind::Partial);
    }
    if lower.ends_with(".ytdl") {
        return Some(ArtifactKind::Metadata);
    }
    None
}

/// Returns `true` when a lowercased artifact name contains a yt-dlp
/// per-format fragment marker like `.f137.` before its `.part` suffix.
fn contains_fragment_marker(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut index = 0;
    while index + 3 < bytes.len() {
        if bytes[index] == b'.' && bytes[index + 1] == b'f' {
            let mut cursor = index + 2;
            while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                cursor += 1;
            }
            if cursor > index + 2 && bytes.get(cursor) == Some(&b'.') {
                return true;
            }
        }
        index += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIDEO_ID: &str = "jNQXAC9IVRw";

    #[test]
    fn validates_safe_single_component_artifact_names() {
        for valid in [
            "Me at the zoo [jNQXAC9IVRw].mp4.part",
            "001 - First [jNQXAC9IVRw].m4a.part",
            "001 - First [jNQXAC9IVRw].f137.mp4.part",
            "001 - First [jNQXAC9IVRw].mp4.part-Frag12",
            "Me at the zoo [jNQXAC9IVRw].mp4.ytdl",
            "فيديو [jNQXAC9IVRw].mp4.part",
            "clip 🎬 [jNQXAC9IVRw].mp4.part",
            "normal-file.part",
        ] {
            assert!(
                validate_artifact_file_name(valid).is_ok(),
                "expected valid artifact name: {valid}"
            );
        }

        assert_eq!(
            validate_artifact_file_name(""),
            Err(ArtifactNameError::Empty)
        );
        assert_eq!(
            validate_artifact_file_name(&"a".repeat(MAX_ARTIFACT_FILE_NAME_BYTES + 1)),
            Err(ArtifactNameError::TooLong)
        );
        assert_eq!(
            validate_artifact_file_name(".."),
            Err(ArtifactNameError::ParentReference)
        );
        assert_eq!(
            validate_artifact_file_name("."),
            Err(ArtifactNameError::ParentReference)
        );
        for separator in ["../outside.part", "nested/file.part", "nested\\file.part"] {
            assert_eq!(
                validate_artifact_file_name(separator),
                Err(ArtifactNameError::PathSeparator),
                "name: {separator}"
            );
        }
        assert_eq!(
            validate_artifact_file_name("bad\nname.part"),
            Err(ArtifactNameError::ControlCharacter)
        );
        assert_eq!(
            validate_artifact_file_name(" leading.part"),
            Err(ArtifactNameError::SurroundingWhitespace)
        );
        assert_eq!(
            validate_artifact_file_name("trailing.part "),
            Err(ArtifactNameError::SurroundingWhitespace)
        );
        for forbidden in [
            "bad<name.part",
            "bad>name.part",
            "bad:name.part",
            "bad\"name.part",
            "bad|name.part",
            "bad?name.part",
            "bad*name.part",
        ] {
            assert_eq!(
                validate_artifact_file_name(forbidden),
                Err(ArtifactNameError::ForbiddenCharacter),
                "name: {forbidden}"
            );
        }
        for error in [
            ArtifactNameError::Empty,
            ArtifactNameError::TooLong,
            ArtifactNameError::PathSeparator,
            ArtifactNameError::ParentReference,
            ArtifactNameError::ControlCharacter,
            ArtifactNameError::SurroundingWhitespace,
            ArtifactNameError::ForbiddenCharacter,
        ] {
            assert!(!error.reason().is_empty());
            assert!(!error.to_string().is_empty());
        }
    }

    #[test]
    fn classifies_job_owned_artifacts_and_rejects_final_or_unrelated_files() {
        assert_eq!(
            classify_job_artifact_name("Me at the zoo [jNQXAC9IVRw].mp4.part", VIDEO_ID, None),
            Some(ArtifactKind::Partial)
        );
        assert_eq!(
            classify_job_artifact_name("Me at the zoo [jNQXAC9IVRw].f137.mp4.part", VIDEO_ID, None),
            Some(ArtifactKind::Fragment)
        );
        assert_eq!(
            classify_job_artifact_name(
                "Me at the zoo [jNQXAC9IVRw].mp4.part-Frag12",
                VIDEO_ID,
                None
            ),
            Some(ArtifactKind::Fragment)
        );
        assert_eq!(
            classify_job_artifact_name("Me at the zoo [jNQXAC9IVRw].mp4.ytdl", VIDEO_ID, None),
            Some(ArtifactKind::Metadata)
        );

        // Planned stem ownership works even if a template omitted the marker.
        assert_eq!(
            classify_job_artifact_name("Custom title.mp4.part", VIDEO_ID, Some("Custom title")),
            Some(ArtifactKind::Partial)
        );

        // Final outputs, unrelated IDs, and arbitrary files never classify.
        for (name, stem) in [
            ("Me at the zoo [jNQXAC9IVRw].mp4", None),
            ("Other video [_OBlgSz8sSM].mp4.part", None),
            ("Me at the zoo [jNQXAC9IVRw].txt", None),
            ("notes.txt", None),
            ("Custom title.mp4", Some("Custom title")),
            ("Custom title.mp4.part", Some("Different title")),
            ("../escape [jNQXAC9IVRw].mp4.part", None),
        ] {
            assert_eq!(
                classify_job_artifact_name(name, VIDEO_ID, stem),
                None,
                "name: {name}, stem: {stem:?}"
            );
        }
    }

    #[test]
    fn artifact_kind_roundtrips_all_wire_values() {
        for kind in ArtifactKind::ALL {
            assert_eq!(ArtifactKind::parse(kind.as_str()), Some(kind));
            assert_eq!(kind.to_string(), kind.as_str());
        }
        assert_eq!(ArtifactKind::ALL.len(), 3);
        assert_eq!(ArtifactKind::parse("final"), None);
        assert_eq!(ArtifactKind::parse("PARTIAL"), None);
    }
}
