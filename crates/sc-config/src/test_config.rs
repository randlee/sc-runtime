#![cfg(test)]

//! Internal tests also exercise the private preset loader.

#[path = "../tests/app_name.rs"]
mod app_name;
#[path = "../tests/atm_bd_consumer.rs"]
mod atm_bd_consumer;
#[path = "../tests/directory.rs"]
mod directory;
#[path = "../tests/dotenv.rs"]
mod dotenv;
#[path = "../tests/environment.rs"]
mod environment;
#[path = "../tests/errors.rs"]
mod errors;
#[path = "../tests/files.rs"]
mod files;
#[path = "../tests/formats.rs"]
mod formats;
#[path = "../tests/key_paths.rs"]
mod key_paths;
#[path = "../tests/layers.rs"]
mod layers;
#[path = "../tests/process.rs"]
mod process;
#[path = "../tests/sources.rs"]
mod sources;
#[path = "../tests/standard.rs"]
mod standard;
#[path = "../tests/support/mod.rs"]
pub(crate) mod support;
#[path = "../tests/write.rs"]
mod write;
