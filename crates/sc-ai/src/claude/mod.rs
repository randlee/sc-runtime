//! Claude Code adapter pieces: spawn arguments and the stream-json mapper.
//! Prototype of the wave 2 design; the actor and adapter are not part of it.
pub(crate) mod argv;
pub(crate) mod map;

#[cfg(test)]
#[path = "../../tests/claude/mod.rs"]
mod tests;
