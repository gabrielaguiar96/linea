#!/usr/bin/env bash
# For the translate-gate workflow alone: has `linea` carry the translator, which it does not yet use, to see that it links, what
# it then loads and how much it grows. It changes the checkout.
set -euo pipefail
cd "$(dirname "$0")/../.."
awk '{ print } /^\[dependencies\]$/ { print "linea-translate = { path = \"../crates/linea-translate\" }" }' src-tauri/Cargo.toml > Cargo.new
mv Cargo.new src-tauri/Cargo.toml
cat > src-tauri/src/main.rs <<'RS'
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::var_os("LINEA_GATE_TRANSLATE").is_some() {
        use linea_translate::{provision::Pins, Engine, Local, Translator};
        let local = Local::new(std::path::Path::new("cache"), Pins::default());
        println!("{:?}", tauri::async_runtime::block_on(local.prepare(Engine::OpusEnPt, Box::new(|_| {}))));
    }
    linea_lib::run()
}
RS
