//! Shared utilities for the Rust adapter layer.
//! Provides capability and audit abstractions for the environment, filesystem,
//! network, time, randomness, process, and target subsystems.

pub mod capability;
pub mod env;
pub mod fs;
pub mod network;
pub mod process;
pub mod random;
pub mod target;
pub mod time;
