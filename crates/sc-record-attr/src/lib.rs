//! No-op stand-in for `sc_lint_attributes::sc_lint`.
//!
//! sc-lint reads `#[sc_lint(...)]` / `#[sc_record(...)]` attributes from source
//! text; it does not need the macro to do anything. This crate accepts any
//! arguments and returns the annotated item unchanged, so record annotations
//! compile without the unreleased `sc-lint-attributes`.
//!
//! Removal condition: delete this crate once a `sc-lint-attributes` release
//! with `record(...)` is on crates.io, and point the dependency back at it.

use proc_macro::TokenStream;

/// Accepts any arguments and returns the item unchanged.
#[proc_macro_attribute]
pub fn sc_lint(_args: TokenStream, item: TokenStream) -> TokenStream {
    item
}
