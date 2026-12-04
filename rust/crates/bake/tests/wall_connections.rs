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
fn the_contact_profile_resolves_inside_a_design_pixel() {
    for scale in [2, 4, 8] {
        let n = 16 * scale;
        let contact = wall_overlay(1, false, scale as f64);
        let mut contact_detail = 0;
        for y in 0..n - 1 {
            for x in 0..n {
                let at = 4 * (y * n + x);
                let below = at + 4 * n;
                if y / scale != (y + 1) / scale {
                    continue;
                }
                if contact.alb[at + 3] != contact.alb[below + 3] {
                    contact_detail += 1;
                }
            }
        }
        assert!(contact_detail >= n);
    }
}

#[test]
fn geological_contacts_shade_only_the_first_adjacent_design_pixel() {
    for s in [1, 2, 4, 8] {
        let n = 16 * s;
        for mask in 0..16 {
            let frame = bake::ground_pieces::cliff_contact(mask, s as f64);
            for y in 0..n {
                for x in 0..n {
                    let d = [y, n - 1 - x, n - 1 - y, x]
                        .into_iter()
                        .enumerate()
                        .filter(|(dir, _)| mask & (1 << dir) != 0)
                        .map(|(_, d)| d)
                        .min()
                        .unwrap_or(n);
                    let i = 4 * (y * n + x);
                    if d < s {
                        assert_eq!(frame.alb[i], 255);
                        assert_eq!(
                            frame.alb[i + 3],
                            (64. * (1. - (d as f64 + 0.5) / s as f64)).round() as u8
                        );
                    } else {
                        assert_eq!(frame.alb[i + 3], 0);
                    }
                }
            }
        }
    }
}
