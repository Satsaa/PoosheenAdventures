# Spiral stair studies

Each pair replaces the same two 2×2 models in a temporary content folder. The first step rests directly on the floor. The circular opening is flush with the tile. The downward stairs need the enclosed thing definition so the automatic floor-decoration rule leaves the outline on the railings. Each set of five well ramps darkens one material towards the same unlit depth.

Bake a pair from the workspace root with `oak`, `iron` or `stone` as the style.

```sh
style=oak
example=crates/art/examples/stair-designs
output=$(mktemp -d)
cp -r content "$output/content"
cp "$example/$style/"*.ron "$output/content/models/"
cp "$example/ramps/"*.ron "$output/content/ramps/"
cp "$example/things/"*.ron "$output/content/things/"
CONTENT="$output/content" cargo run -p pa_art --example art-sheet -- "$output/$style" --only spiral-up,spiral-down --px 32 --times 4 --day
```
