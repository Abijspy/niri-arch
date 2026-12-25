//! Shared code of Desktop Studio and SDDM Studio.
pub mod desktop;
pub mod live;
pub mod sddm;
pub mod sddm_window;
pub mod settings;
pub mod system;
pub mod ui;

/// Errors are sentences for the person using the app.
pub type Res<T> = Result<T, String>;
