# Rust SDF sprite study

![South-facing Poosheen](cat.png) ![Closed chest](chest.png) ![Opened chest](open.png)

Run from this directory with Cargo installed. The command overwrites the three transparent 96 × 96 PNGs here and keeps build artifacts outside the repository.

```sh
cargo run --release --locked --target-dir "${TMPDIR:-/tmp}/pa-sdf-bake"
```

Both output paths use [the same model definitions](src/subjects.rs) and the project’s Rust baker. The hero’s face markings sit on the rounded head. The chest has a hollow base, a curved lid on a rear hinge, brass hoops, rivets and a raised lock. Both chest poses share a framing transform.

Add `-- --ink` to the command to bake the [pixel gallery](../README.md) assets for 16 and 32 pixels per tile. The pixel bakes read material and surface data directly from the baker. The smoothing and shadows below apply only to the 96 px previews.

The baker supplies the cabinet projection, albedo, normals, height and material tags. A finishing pass adds warm directional light, a rim, sharper highlights on brass, local height occlusion, a narrow ink silhouette and a translucent contact shadow. It averages 16 alpha-weighted samples per output pixel.

**Why use this approach?** Small shape changes, surfaces and poses stay in Rust alongside the original models. The fittings affect shadows and highlights automatically. The framing and face paint are tuned for these specific poses. Other directions and animation frames need a visual check. The PNGs contain fixed lighting. For dynamic game lighting, use the baker's original Sprite channels before the finishing pass to avoid shading the same surface twice.
