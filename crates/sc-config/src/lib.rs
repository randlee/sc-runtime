#![doc = include_str!("../README.md")]

mod app_name;
mod constants;
mod error;
mod formats;
mod layers;
mod load;
mod provenance;
mod sources;
mod standard;

pub use app_name::AppName;
pub use error::ConfigError;
pub use layers::{Layer, LayerSource, Layers, Resolved};
pub use load::{Loader, load};
pub use provenance::{ResolvedRow, Source, SourceKind};
pub use sources::{EnvSource, FileSource, ValueSource};
pub use standard::{Slot, StandardContext, StandardLayers};
