//! Dwell's authoritative server core (ARCHITECTURE.md §4): no sockets, threads it doesn't own or
//! OS calls; the host feeds it transport events, calls `Server::step` at SIM_HZ and drains the
//! outbox. The same core runs in the native server and in the browser's local mode.

pub mod app_version;
pub mod blasts;
pub mod clock;
pub mod creatures;
pub mod entropy;
pub mod farwater;
pub mod felling;
pub mod fixed_step;
pub mod herds;
pub mod jobs;
pub mod lava;
pub mod lod_propagation;
pub mod loose_items;
pub mod scene;
pub mod server;
pub mod sky_columns;
pub mod travel;
pub mod water;
pub mod watergrid;
pub mod watergrid_fv;
pub mod worldgen_pool;
