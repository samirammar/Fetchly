//! About & diagnostics page (T-605): app/engine/system details, sanitized
//! copyable diagnostics, open-logs action, localized player keyboard
//! shortcuts from T-603 metadata, and allowlisted local documentation links.

pub mod clipboard;
pub mod logic;
pub mod page;

pub use page::AboutPage;
