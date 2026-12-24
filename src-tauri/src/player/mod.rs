//! Linea's own player: the queue lives on disk, its engine is the YouTube Music page (`crate::ytmusic`), and the
//! `main` window is the player's window.
pub mod commands;
pub mod store;
pub mod window;
