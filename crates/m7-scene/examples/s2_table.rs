//! The checksum of 10,000 S2 cells computed from the Busa's world frame
//! (`s2frame::table_checksum`), to check that every machine partitions the world alike.
//! Natively: `cargo run --release -p m7-scene --example s2_table`. In wasm32: built with
//! `--target wasm32-unknown-unknown`, the module exports `m7_s2_table`, which
//! `tools/s2-table.mjs` calls under node.

fn checksum() -> u64 {
    let f = m7_scene::s2frame::S2Frame::of(&m7_scene::geo::Tangent::new(45.885, 10.842));
    m7_scene::s2frame::table_checksum(&f)
}

#[unsafe(no_mangle)]
pub extern "C" fn m7_s2_table() -> u64 {
    checksum()
}

fn main() {
    println!("{:016x}", checksum());
}
