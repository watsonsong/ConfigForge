// The game logic and generated accessors are compiled together.
#![allow(dead_code, unused_imports)]
use config_forge_runtime_serde_json_reader::FsJsonRuntimeDataLoader;
mod client {
    include!("out/client/game.rs");
}
#[cfg(feature = "dual")]
mod server {
    include!("out/server/game.rs");
}
use client::GameData;
include!("example.rs");

fn main() {
    let data = GameData::load(&FsJsonRuntimeDataLoader::new("out/client/json")).unwrap();
    check(&data);
}
