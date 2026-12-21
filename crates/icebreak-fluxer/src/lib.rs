//! Fluxer's account, instance and room identity, its HTTP surface and the
//! service that keeps them in step with the rest of Icebreak.
//!
//! Each account owns its HTTP limits, session and Gateway state.

#![deny(missing_docs)]

pub mod api;
pub mod auth;
pub mod client;
pub mod error;
pub mod gateway;
pub mod http;
pub mod id;
pub mod instance;
pub mod media;
pub mod model;
pub mod network;
pub mod service;
pub mod transport;
pub mod upload;
pub mod voice;
