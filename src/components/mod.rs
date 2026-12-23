//! Shared UI components for the Fetchly shell (T-106).
//!
//! Components are reusable across later feature screens (T-306, T-307, T-503,
//! T-601, …); some are not referenced by the placeholder pages yet, so the
//! module allows dead code until those tasks wire them in.

#![allow(dead_code, unused_imports)]

pub mod button;
pub mod empty_state;
pub mod error_banner;
pub mod icon;
pub mod modal;
pub mod progress_bar;
pub mod skeleton;
pub mod spinner;
pub mod toast;

pub use button::{Button, ButtonSize, ButtonVariant};
pub use empty_state::EmptyState;
pub use error_banner::ErrorBanner;
pub use icon::{BrandMark, BrandMarkVariant, Icon, IconName};
pub use modal::Modal;
pub use progress_bar::ProgressBar;
pub use skeleton::{Skeleton, SkeletonVariant};
pub use spinner::{Spinner, SpinnerSize};
pub use toast::ToastHost;
