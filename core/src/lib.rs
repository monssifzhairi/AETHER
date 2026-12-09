//! AETHER simulation core (std-only).
//!
//! Module boundaries (see docs/ARCHITECTURE.md):
//! - `rng`       deterministic PRNG (xoshiro256++), the only source of randomness
//! - `json`      minimal JSON value model, parser and writer
//! - `config`    experiment configuration (defaults + JSON overrides)
//! - `genes`     genome representation, mutation, crossover, distance
//! - `brain`     tiny MLP policy (forward + backprop)
//! - `memory`    episodic / spatial / social memory
//! - `organism`  identity, body, vitals, lifecycle
//! - `perception` sensory model (FOV, light modulation)
//! - `decision`  goal selection (utility) + policy decision
//! - `action`    action space and execution against the world
//! - `learning`  online REINFORCE updates (never inherited)
//! - `reproduction` courtship, birth, inheritance
//! - `world`     2D environment, resources, spatial hash, tick pipeline
//! - `stats`     population statistics, genetic diversity, generations
//! - `events`    event log (ring buffer with global sequence)
//! - `persist`   SQLite persistence via system libsqlite3 FFI
//! - `ws`        RFC 6455 WebSocket server (handshake + frame codec)
//! - `protocol`  JSON message construction for the WS protocol
//! - `server`    simulation loop + command handling + broadcast
pub mod action;
pub mod brain;
pub mod config;
pub mod decision;
pub mod events;
pub mod genes;
pub mod json;
pub mod learning;
pub mod memory;
pub mod organism;
pub mod perception;
pub mod persist;
pub mod protocol;
pub mod reproduction;
pub mod rng;
pub mod server;
pub mod stats;
pub mod world;
pub mod ws;
