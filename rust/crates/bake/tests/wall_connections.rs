use bake::ground_pieces::wall_overlay;

#[test]
fn flat_wall_overlays_cover_exactly_the_selected_edges_at_every_resolution() {
    for scale in [1.0, 2.0, 4.0, 8.0] {
        let n = (16.0 * scale) as usize;
        for upper in [false, true] {
            for bits in 0..16 {
                let overlay = wall_overlay(bits, upper, scale);
                let alpha = |x, y| overlay.alb[(y * n + x) * 4 + 3];
                for (dir, (x, y)) in [(n / 2, 0), (n - 1, n / 2), (n / 2, n - 1), (0, n / 2)]
                    .into_iter()
                    .enumerate()
                {
                    assert_eq!(alpha(x, y) != 0, bits & (1 << dir) != 0);
                }
                assert_eq!(alpha(n / 2, n / 2), 0);
            }
        }
        let foot = wall_overlay(1, false, scale);
        let cap = wall_overlay(1, true, scale);
        let row = (2.0 * scale) as usize;
        assert!(foot.alb[4 * (row * n + n / 2) + 3] > 0);
        assert_eq!(cap.alb[4 * (row * n + n / 2) + 3], 0);
    }
}

#[test]
fn wall_contact_sprites_use_the_authored_grayscale_pixels() {
    let source = include_bytes!("../../../../demo/assets/terrain/wall-contacts.bmp");
    assert_eq!(&source[0..2], b"BM");
    let field = |at| u32::from_le_bytes(source[at..at + 4].try_into().unwrap()) as usize;
    let (offset, width, height) = (field(10), field(18), field(22));
    assert_eq!((width, height), (16 * 16, 2 * 16));
    assert_eq!(&source[28..30], &24_u16.to_le_bytes());
    assert_eq!(field(30), 0);
    for upper in [false, true] {
        for mask in 0..16 {
            for scale in [1, 2, 4, 8] {
                let frame = wall_overlay(mask, upper, scale as f64);
                for y in 0..16 * scale {
                    for x in 0..16 * scale {
                        let column = mask as usize * 16 + x / scale;
                        let row = height - 1 - (usize::from(upper) * 16 + y / scale);
                        let at = offset + 3 * (row * width + column);
                        let gray = source[at];
                        assert_eq!(&source[at..at + 3], &[gray; 3]);
                        assert_eq!(frame.alb[4 * (y * 16 * scale + x) + 3], gray);
                        if mask == 0 { assert_eq!(gray, 0); }
                    }
                }
            }
        }
    }
}
