// Calls the wasm32 build of `crates/m7-scene/examples/s2_table.rs` and prints its checksum,
// to compare with the native run (`s2frame::tests::same_numbers_everywhere`).
//   cargo build --release -p m7-scene --example s2_table --target wasm32-unknown-unknown
//   node tools/s2-table.mjs target/wasm32-unknown-unknown/release/examples/s2_table.wasm
import { readFileSync } from "node:fs";
const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), {});
console.log(BigInt.asUintN(64, instance.exports.m7_s2_table()).toString(16).padStart(16, "0"));
