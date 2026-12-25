//! The one way out: the kernel's only HTTP client, and the egress adapter on top of it.

pub mod authorities;
pub mod client;
pub mod cluster_api;
pub mod effects;
pub mod egress;
pub mod secret;
pub mod sign;
pub mod stores;
pub mod telemetry;
pub mod vault;
