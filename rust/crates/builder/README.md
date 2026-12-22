# World Builder kernels

The native Rust library and the browser worker use the same source. The JavaScript step scheduler owns checkpoints, weighted productions, content catalogs and previews. Rust receives resolved masks, costs, numeric IDs and ordered edges. There is no asset or item registry inside this crate.

| Module | Operations |
| --- | --- |
| `atlas` | Climate warp and interpolation, relief profiles, underwater depth sweeps |
| `walls` | Angular corner repairs and coupled toe and crest settlement |
| `territory` | Weighted growth over terrain triangles and terrace claims |
| `travel` | Diagonal walking areas, bottlenecks, directed exploration with prerequisites |
| `expansion` | Multi-source shortest-path forest for crossing demand |
| `inventory` | Ordered discovery waves, alternative requirements, equipment grants and directed routes |
| `geometry` | Disc and ray targets and tile supercover |

## Build and verification

Run from the repository root with Rust and its `wasm32-unknown-unknown` target installed.

```sh
python3 world-builder/build.py
node --test world-builder/rust-core.test.js
cargo test --manifest-path rust/Cargo.toml -p world_builder
cargo clippy --manifest-path rust/Cargo.toml -p world_builder --all-targets -- -D warnings
cargo clippy --manifest-path rust/Cargo.toml -p world_builder --target wasm32-unknown-unknown -- -D warnings
```

`build-rust.py` builds the kernels alone with rustc. The full page embeds the module, so it can load offline without a server. Node reads `rust-core.wasm` next to the bridge. Set `WORLD_BUILDER_JS=1` for the Node reference path. Both environments use JavaScript when WebAssembly is unavailable.

The worker copies input arrays in batches. The synchronous ABI retains scratch buffers and returns independent copies. A call that allocates can grow Wasm memory, so refresh all typed views after it. Native tile masks use four edge bits in north, east, south, west order. The coarser atlas uses four triangles per survey cell.

## Replay a real map

```sh
node rust/crates/builder/capture.cjs /tmp/seed-2.wb 2 320 240
cargo run --manifest-path rust/Cargo.toml -p world_builder --release --bin builder-replay -- /tmp/seed-2.wb 10
```

Capture accepts the file path, seed, width, height and optional JSON settings. It runs the JavaScript reference and exports the walking survey and built travel links. The standalone Rust executable checks every tile label and the ordered visit list on each repetition. Its timings exclude capture, file reads and comparison. They measure two kernels only.

The little-endian `WB01` stream has six 32-bit header fields after its magic bytes. These are width, height, start area, area count, edge count and visit count. The payload contains a byte per tile for levels, then a byte per tile for triangle masks, then 32-bit reference labels. Each edge has four 32-bit words for origin, destination, one-way flag and prerequisite area (all bits set for none). Ordered 32-bit reference visits end the file.
