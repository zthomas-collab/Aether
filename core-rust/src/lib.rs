//! Shared packet, identity, media, and persistence APIs for MuleNet.
#[cfg(feature = "mobile")]
pub mod chunks;
#[cfg(feature = "mobile")]
pub mod crypto;
#[cfg(feature = "mobile")]
mod mobile;
#[cfg(feature = "mobile")]
pub mod queue;
#[cfg(feature = "mobile")]
pub mod ratchet;
pub mod wire;

#[cfg(feature = "mobile")]
pub use crypto::{open_message, seal_message, Identity};
pub use wire::{InnerPayload, MeshPacket};

#[cfg(feature = "mobile")]
uniffi::setup_scaffolding!();

#[cfg(all(test, feature = "mobile"))]
mod tests;
