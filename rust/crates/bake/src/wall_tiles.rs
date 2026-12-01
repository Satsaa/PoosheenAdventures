//! The shared wall tileset is an ordinary 24-bit bitmap. Packing enlarges its painted
//! pixels with nearest-neighbour sampling, independent of terrain and camera position.
use crate::sheet::Sprite;
use content::{tile, FaceKind};
use model::MAT;

const FACE_ART: &[u8] = include_bytes!("../../../../demo/assets/terrain/wall-faces.bmp");

pub(crate) fn bitmap_pixel(bitmap: &[u8], x: usize, y: usize) -> [u8; 3] {
    let field = |at| i32::from_le_bytes(bitmap[at..at + 4].try_into().unwrap());
    let width = field(18) as usize;
    let height = field(22);
    let stride = (width * 3 + 3) & !3;
    let row = if height > 0 {
        height as usize - 1 - y
    } else {
        y
    };
    let i = field(10) as usize + row * stride + x * 3;
    [bitmap[i + 2], bitmap[i + 1], bitmap[i]]
}

pub fn wall_tile(ground: u8, shape: usize, scale: usize) -> Sprite {
    use FaceKind::*;
    let face = tile(tile(ground).face_ground.unwrap_or(ground)).face;
    let row = match face {
        Earth => 0,
        Sandstone => 1,
        Rock => 2,
        Ice => 3,
        Brick => 4,
        Cave => 5,
        Cloud => 6,
        Wood => 7,
        Stairs => 8,
        Water => 9,
        Sea => 10,
        Lava => 11,
    };
    let material = match face {
        Water => MAT::FALL,
        Sea => MAT::SEA,
        Lava => MAT::LAVA,
        Cloud => MAT::CLOUD,
        _ => MAT::DIFFUSE,
    };
    let pixels: [[u8; 3]; 256] =
        std::array::from_fn(|i| bitmap_pixel(FACE_ART, shape * 16 + i % 16, row * 16 + i / 16));
    let light = pixels.map(|[r, g, b]| (f64::from(r) + 2.0 * f64::from(g) + f64::from(b)) / 1020.0);
    let mut sprite = Sprite::new(16 * scale, 16 * scale, 0.0, 0.0);
    sprite.scale = scale as f64;
    for y in 0_usize..16 {
        for x in 0_usize..16 {
            let i = y * 16 + x;
            let color = pixels[i].map(f64::from);
            let nx = light[y * 16 + x.saturating_sub(1)] - light[y * 16 + (x + 1).min(15)];
            let ny = light[y.saturating_sub(1) * 16 + x] - light[(y + 1).min(15) * 16 + x];
            let emit = (face == Lava && color[0] >= 180.0).then_some(color);
            for dy in 0..scale {
                for dx in 0..scale {
                    sprite.set(
                        x * scale + dx,
                        y * scale + dy,
                        color,
                        nx,
                        ny,
                        1.0,
                        light[i] * 0.06,
                        emit,
                        material,
                    );
                }
            }
        }
    }
    sprite
}

/// Artist-painted island silhouette above a chasm, with a second bitmap row for relief.
pub fn floating_rock(mask: usize, scale: usize) -> Sprite {
    const ART: &[u8] = include_bytes!("../../../../demo/assets/terrain/floating-rock.bmp");
    let mut sprite = Sprite::new(16 * scale, 16 * scale, 0.0, 0.0);
    sprite.scale = scale as f64;
    for y in 0..16 {
        for x in 0..16 {
            let color = bitmap_pixel(ART, mask * 16 + x, y);
            if color == [255, 0, 255] { continue; }
            let level = f64::from(bitmap_pixel(ART, mask * 16 + x, y + 16)[0]) / 255.0;
            let ny = if level < 1.0 { 0.8 } else { 0.0 };
            for dy in 0..scale {
                for dx in 0..scale {
                    sprite.set(x*scale+dx,y*scale+dy,color.map(f64::from),0.0,ny,1.0,(level-1.0)*0.75,None,MAT::DIFFUSE);
                }
            }
        }
    }
    sprite
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::T;

    #[test]
    fn four_wall_frames_keep_the_artists_pixels_at_each_detail_setting() {
        assert_eq!(&FACE_ART[..2], b"BM");
        assert_eq!(u16::from_le_bytes(FACE_ART[28..30].try_into().unwrap()), 24);
        assert_eq!(u32::from_le_bytes(FACE_ART[30..34].try_into().unwrap()), 0);
        let width = i32::from_le_bytes(FACE_ART[18..22].try_into().unwrap());
        let height = i32::from_le_bytes(FACE_ART[22..26].try_into().unwrap());
        assert_eq!((width, height), (64, 192));
        let grounds = [
            T::GRASS,
            T::SAND,
            T::STONE,
            T::SNOW,
            T::WALL,
            T::CAVEWALL,
            T::CLOUD,
            T::PLANK,
            T::STAIRS,
            T::WATER,
            T::DEEP,
            T::LAVA,
        ];
        for (row, g) in grounds.into_iter().enumerate() {
            for shape in 0..4 {
                for scale in [1, 2, 4, 8] {
                    let tile = wall_tile(g, shape, scale);
                    for y in 0..16 {
                        for x in 0..16 {
                            let expected = bitmap_pixel(FACE_ART, shape * 16 + x, row * 16 + y);
                            for (dx, dy) in [(0, 0), (scale - 1, scale - 1)] {
                                let i = 4 * ((y * scale + dy) * tile.w + x * scale + dx);
                                assert_eq!(&tile.alb[i..i + 3], &expected);
                                assert_eq!(tile.alb[i + 3], 255);
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(wall_tile(T::PATH, 0, 1).alb, wall_tile(T::GRASS, 0, 1).alb);
    }
}
