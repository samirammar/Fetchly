//! Local library page with pure search/filter/format helpers (T-503) and the
//! local `<video>` player for downloaded files (T-504).

pub mod filter;
pub mod page;
pub mod player;

pub use page::LibraryPage;
#[allow(unused_imports)]
pub use player::LocalPlayer;
