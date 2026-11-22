//! The one way out: the kernel's only HTTP client, and the egress door on top of it.

pub mod authorities;
pub mod client;
pub mod cluster_api;
pub mod door;
pub mod effects;
pub mod mac;
pub mod secret;
pub mod sign;
pub mod telemetry;
pub mod vault;
