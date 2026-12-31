#![doc = include_str!("../README.md")]

mod app_name;
mod cache;
pub mod codes;
mod constants;
mod dotenv;
mod formats;
mod layers;
mod load;
mod provenance;
mod sources;
mod standard;
mod write;

pub use app_name::AppName;
pub use cache::DirectoryCache;
pub use codes::ConfigError;
pub use dotenv::DotEnvSource;
pub use layers::{Layer, LayerSource, Layers, Resolved};
#[cfg(test)]
pub(crate) use load::Loader;
pub use load::load;

#[cfg(test)]
extern crate self as sc_config;
#[cfg(test)]
mod test_config;
pub use provenance::{ResolvedRow, Source, SourceKind};
pub use sources::{EnvSource, FileSource, ValueSource};
pub use standard::{Slot, StandardContext, StandardLayers};
pub use write::write_file;
