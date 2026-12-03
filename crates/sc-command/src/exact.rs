//! Shared object-key checks for the envelope and [`OpError`](crate::OpError) decoders.

use std::fmt::Display;

pub(crate) fn discriminant(message: impl Display) -> String {
    format!("{}: {message}", crate::DISCRIMINANT_CODE)
}
