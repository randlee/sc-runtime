//! One Tauri command backed by the daemon's existing operations.

mod bridge;
/// Desktop-owned structured error codes.
pub mod codes;
mod plugin;

pub use bridge::Bridge;
pub use codes::DesktopError;
pub use plugin::plugin;
