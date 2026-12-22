# Poosheen sprite linework

## Live lighting

[Drag the light](lighting.html) · [Animated preview](lighting.gif) · [Screenshot](lighting.png) · [Surface maps](rim/maps/)

The rim baker commands below rebuild both standalone pages. In the live preview, drag across either scene or focus it and use the arrow keys to park the light. Toggle **Bump** and **Specular** separately. **Reflections** isolates the specular contribution. The moving light starts paused when the browser requests reduced motion.

The [map exporter](sdf/src/ink/rim/maps.rs) resolves unlit geometry at each native pixel. The maps share the same binary alpha mask. Read their channels as linear data with nearest sampling.

| Map | Encoding |
|---|---|
| Normal | RGB encodes east, south and up. Remap each channel from 0–1 to −1–1 and normalize. |
| Height | Grayscale from 0 to 1.25 tiles above ground. |
| Surface | R is the byte index into `palette.json`, G the specular weight normalized to 0–1, and B the half-vector exponent in integer units. |

[The preview renderer](relight.js) reconstructs the surface position using the cabinet projection. It uses five diffuse color bands, a cool edge light and a moving warm point light. Relief blends between a camera-facing plane and the measured surface. The brass highlight is tighter than the wood sheen. Fur and cloth are matte. Shadows trace only the visible height map of each sprite, so hidden surfaces and adjacent objects cannot cast shadows here. The browser demo runs independently of the game's shaders.

## Rim light baker

[Open the standalone lighting study](rim.html) · [Preview](rim.png) · [Transparent PNGs](rim/) · [Rust source](sdf/src/ink/rim.rs)

Run these commands from `sprite-lab` to rebuild the lighting study.

```sh
(cd sdf && cargo run --release --locked -- --rim)
node rim-gallery.cjs
```

The baker uses the same cabinet projection and material samples as the linework study. It renders a separate three-quarter action pose alongside the idle tabby and both chest poses. Each pose has a single model for both pitches. The PNGs are static, with 24 × 24 and 48 × 48 transparent frames for 16 and 32 pixels per tile.

The [lighting pass](sdf/src/ink/rim.rs) reconstructs surface positions and traces rays through the signed surfaces to check whether the key and back lights reach each pixel. Local tangent planes distinguish overlapping forms from continuous slopes. Five colors per material separate the shadow and light bands. Bright edges stay inside the silhouette. The fixed portion of the chest shares the same shading across both lid poses for each light direction.

Switch the key light to compare two offline bakes. **Materials** shows the base colors, **Shadows** shows the light bands, cast shadows and contact shadows, and **Highlights** isolates edge lighting and reflections. The arcade backdrop and baseline adjustment only appear in the preview. The transparent files retain their original pivots. The study has no animation or game atlas integration.

## Ink passes 03–06

[Standalone gallery](index.html) · [Before and after](models.png) · [Sprite comparison](comparison.png) · [Ink masks](lines.png) · [Edge sources](edges.png)

The [model definitions](sdf/src/subjects.rs) build a round gray tabby with a mint scarf, a centered brass brooch and a striped tail, plus a red chest with a barrel lid and brass fittings. The lid rotates around a rear hinge. Select **Compare** in the gallery to put the current bakes above the previous ones. The previous sprites and masks are frozen PNG snapshots under `previous/`.

All four passes share one Rust render of each pose. Every style receives the same camera, lighting, surface samples, markings and palette. The output grid has 16 or 32 pixels per ground tile. Transparent 24 × 24 and 48 × 48 frames leave room for height. The chest shares its fixed lower layer between the closed and open poses. The hero has a half-pixel horizontal offset to center the face on a pixel column.

## How a pixel earns a line

The [offline line pass](sdf/src/ink.rs) uses visible material IDs, coverage, world normals and height from the [Rust baker](../rust/crates/bake/src/sdf.rs). A material vote gives narrow paint, the keyhole and cloth enough weight to remain visible. The stripes, eyes and smile are painted in the head’s coordinate system. Before choosing strokes, neighboring rows that sample the same shallow groove vote on its position within each wood surface. A glint split across two samples of eye ink keeps the more enclosed pixel. Reflections on the brooch keep their color.

| Pass | Rule | What to compare |
|---|---|---|
| 03 · Selective ink | Combine material seams, folds and overlaps. Protect thin features, suppress parallel duplicates and remove unsupported marks. | The scarf stays legible at 16 px. Short contact lines sometimes disappear. |
| 04 · Connected strokes | Trace paths from both ends along each axis. Score their length and turns, bridge single gaps on the same material and keep the stronger parallel path. | The dark outline reads well on grass. Short diagonal runs can lose to long straight lines. |
| 05 · Light and shadow | Use the signed normal change to distinguish ridges and valleys. Light the exposed edge and recess its shadow side. | Brass and ears catch the light. The wood loses fine plank detail. |
| 06 · Fine contours | Trace on a grid four times finer in each direction. Pool votes by tangent and origin, suppress weaker adjacent lines and move the outline inward at low coverage. | The contour follows the ears closely. Thin features can lose contrast against a similar backdrop. |

The [three alternate passes](sdf/src/ink/variants.rs) work on the same underlying samples as 03. All four decide which side of an edge can carry a stroke. Wood gives up a pixel next to brass. The narrower cloth keeps its color beside fur.

For screen displacement (u, v) and height change h in pixel units, world displacement is (u, v + h, h) in the cabinet projection. The overlap test looks for a departure from both local tangent planes. This avoids outlining a steep continuous surface. At fine resolution the test accounts for rounding of stored heights. The fold test compares normals independently, so it can retain a crease at equal height.

The edge-source view shows the winning reason for each stroke. Pale blue is silhouette, pink is paint, gold is a material seam, purple is a fold, cyan is an overlap, yellow is a highlight and green is a gap filled by a stroke. The 16 px bake omits fine plank grooves.

## Rebuild

Run from this directory with Cargo and Node installed.

```sh
(cd sdf && cargo test --release --locked && cargo run --release --locked -- --ink)
node gallery.cjs
```

The bake writes transparent sprites, line masks and origin masks under ink. The gallery embeds all three sets. The comparison PNGs are browser captures of the gallery. Run the same Cargo command without `--ink` to update the 96 px smooth previews under `sdf/`. This prototype covers the south-facing idle hero and two chest states. Other animation frames and atlas integration remain untested.
