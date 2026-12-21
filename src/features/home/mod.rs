//! Home page, unified YouTube input classification, and search results
//! (T-208).
//!
//! - `state` — pure input classification (URL candidate vs search query) and
//!   race-safe search state machine (stale response rejection, cancel, retry,
//!   search-specific error copy).
//! - `search_results` — search result grid/cards with safe `i.ytimg.com`
//!   thumbnails and Watch navigation.
//! - `page` — `HomePage` unifying the input form, states, and quick links.

pub mod page;
pub mod search_results;
pub mod state;

pub use page::HomePage;
