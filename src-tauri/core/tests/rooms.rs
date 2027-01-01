//! The rooms from end to end: several ymds in this computer, and a server that does what the one of
//! Cloudflare does (`rooms/server.rs`). Nothing here connects to anywhere else, and nothing sounds.
#![cfg(feature = "test-support")]

#[path = "support/folder.rs"]
mod folder;
#[path = "support/own.rs"]
mod own;
#[path = "rooms/server.rs"]
mod server;
#[path = "rooms/way.rs"]
mod way;
#[path = "rooms/ymd.rs"]
mod ymd;

#[path = "rooms/again.rs"]
mod again;
#[path = "rooms/coming.rs"]
mod coming;
#[path = "rooms/getting.rs"]
mod getting;
#[path = "rooms/hostile.rs"]
mod hostile;
#[path = "rooms/real.rs"]
mod real;
#[path = "rooms/turns.rs"]
mod turns;
