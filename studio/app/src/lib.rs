//! Shared code of Desktop Studio, its bar popup and SDDM Studio.
pub mod calc;
pub mod calendar;
pub mod clock;
pub mod compositor;
pub mod desktop;
pub mod live;
pub mod panel;
pub mod scheme;
pub mod sddm;
pub mod sddm_window;
pub mod settings;
pub mod system;
pub mod ui;
pub mod weather;

/// Errors are sentences for the person using the app.
pub type Res<T> = Result<T, String>;
