//! Stateless public wedding and event invitation + RSVP edge frontend for
//! `soiree`.

pub mod backend;
pub mod config;
pub mod email;
pub mod error;
pub mod handlers;
pub mod ics;
pub mod metrics;
pub mod models;
pub mod rate_limit;
pub mod router;
pub mod state;
pub mod venue_map;
