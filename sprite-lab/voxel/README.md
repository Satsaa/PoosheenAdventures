# Voxel sprite bake

Run in this directory with a C++17 compiler and libpng development headers.

```sh
g++ -std=c++17 -O3 -Wall -Wextra bake.cpp -lpng -o /tmp/pa-voxel
/tmp/pa-voxel
```

This writes three transparent 96 × 96 PNGs. The [hero](../../rust/crates/content/src/creatures.rs) inspired the tabby markings, striped tail, teal scarf and brass pin in `cat.png`. The [chest](../../rust/crates/bake/src/objects.rs) uses one sculpture for `chest.png` and `open.png`. Its lid rotates 1.26 radians around the back hinge. The feet end at row 81 and both chest bases at row 80, counting from zero.

The CPU samples solid shapes into a 192³ material grid with two voxels per output pixel along each axis. A south-facing parallel projection keeps the closest voxel at each sample. Local density gradients supply normals. Shadow rays test the volume, then five shades per material and depth outlines keep details legible at game scale.

This method gives crisp silhouettes, consistent hardware and real occlusion as the lid moves. The sculptures are hand-authored for this view. Other angles need checks for facial detail and overlap. The PNGs have binary alpha and baked lighting. This standalone study writes no runtime atlas or lighting maps.

Five local runs with GCC 15.2 and `-O3` took 231–246 ms per set of three, including PNG writes. The median was 243 ms. The output files matched byte for byte across repeat bakes.
