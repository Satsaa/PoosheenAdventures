# Orthographic mesh bake

![South-facing Poosheen](cat.png) ![Closed chest](chest.png) ![Open chest](open.png)

Run `./run.sh` from this folder on Linux with a C++17 compiler and libpng development headers. It compiles into a temporary directory, writes three transparent 96 × 96 PNGs here and prints per-sprite timings. No display, DCC tool or GPU is needed.

## How it works

The models reinterpret the project's [hero](../../rust/crates/content/src/creatures.rs) and [chest](../../rust/crates/bake/src/objects.rs). The baker tessellates parametric surfaces into actual triangles. The striped tail follows a curved spine. The chest has a hollow interior and a curved lid whose fittings all rotate around one rear hinge. Its two states share a pivot.

Two depth buffers capture the mesh from the light and a south-facing orthographic camera. The renderer interpolates normals, applies material-specific lighting and filtered shadows, approximates occlusion from nearby depth samples and inks depth discontinuities. A 5 × 5 sampling grid resolves each output pixel with coverage alpha. The ground origins are (43, 72) for the cat and (48, 68) for the chest. The camera projects each 3D point to the origin plus (x, 0.6y − 0.8z).

| Image | Triangles | Measured CPU time |
| --- | ---: | ---: |
| Cat | 45,872 | 42 ms |
| Closed chest | 134,608 | 103 ms |
| Open chest | 134,608 | 81 ms |

One local GCC 15.2 release build, including mesh construction, rendering and PNG encoding, excluding compilation. A second run reproduced all three PNGs byte for byte.

## Tradeoffs

This approach gives an artist precise control of profiles, trim and hinges. The same geometry can be posed before baking. Rounded boxes are over-tessellated for this output size, and overlapping parts can produce thick ink at joints. The example is a single south-facing pose with lighting baked into the colour. Matching the game's cabinet projection, adding the material and height outputs, and wiring poses and pivots into its atlas would require integration work.
