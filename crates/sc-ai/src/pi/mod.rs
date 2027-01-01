//! pi_agent_rust adapter pieces: spawn arguments and the RPC mapper.
//! Prototype of the wave 2 design; the actor and adapter are not part of it.
pub(crate) mod argv;
pub(crate) mod map;

#[cfg(test)]
#[path = "../../tests/pi/mod.rs"]
mod tests;
