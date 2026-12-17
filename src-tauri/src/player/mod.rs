//! The official YouTube player (plan 5): the frame that holds it is served from `http://localhost`,
//! the queue and the key live on disk, and the `main` window is the player's window.
pub mod account;
pub mod commands;
pub mod frame;
pub mod premium;
pub mod store;
pub mod window;
