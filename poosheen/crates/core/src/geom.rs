//! Tiles are squares cut by both diagonals into four triangles. That is the finest thing the world
//! has: a straight edge follows tile sides, a diagonal one follows tile diagonals. There are no curves.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn step(self, d: Dir8) -> Self {
        let (dx, dy) = d.delta();
        Self::new(self.x + dx, self.y + dy)
    }
}

/// Eight directions, clockwise from north. South is toward the viewer, +y.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[repr(u8)]
pub enum Dir8 {
    N,
    NE,
    E,
    SE,
    S,
    SW,
    W,
    NW,
}

impl Dir8 {
    pub const ALL: [Self; 8] = [
        Self::N,
        Self::NE,
        Self::E,
        Self::SE,
        Self::S,
        Self::SW,
        Self::W,
        Self::NW,
    ];
    pub const CARDINAL: [Self; 4] = [Self::N, Self::E, Self::S, Self::W];

    pub const fn delta(self) -> (i32, i32) {
        match self {
            Self::N => (0, -1),
            Self::NE => (1, -1),
            Self::E => (1, 0),
            Self::SE => (1, 1),
            Self::S => (0, 1),
            Self::SW => (-1, 1),
            Self::W => (-1, 0),
            Self::NW => (-1, -1),
        }
    }

    /// Turned clockwise by `eighths` of a full turn.
    pub const fn turn(self, eighths: i32) -> Self {
        Self::ALL[(self as i32 + eighths).rem_euclid(8) as usize]
    }

    pub const fn opposite(self) -> Self {
        self.turn(4)
    }

    pub const fn diagonal(self) -> bool {
        self as u8 % 2 == 1
    }

    /// How many eighths of a turn apart two directions are, 0 to 4.
    pub const fn apart(self, other: Self) -> u8 {
        let d = (self as i32 - other as i32).rem_euclid(8) as u8;
        if d > 4 { 8 - d } else { d }
    }

    /// Whether a wall facing this way shows its tall side to the viewer.
    pub const fn southward(self) -> bool {
        matches!(self, Self::SE | Self::S | Self::SW)
    }
}

/// One of a tile's four triangles, named by the side it touches.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[repr(u8)]
pub enum Tri {
    N,
    E,
    S,
    W,
}

impl Tri {
    pub const ALL: [Self; 4] = [Self::N, Self::E, Self::S, Self::W];

    pub const fn side(self) -> Dir8 {
        Dir8::CARDINAL[self as usize]
    }

    /// The triangle holding a point of the tile, given in 0..1. A point on a cut goes to N or S over E or W.
    pub fn at(fx: f32, fy: f32) -> Self {
        let (x, y) = (fx - 0.5, fy - 0.5);
        if y.abs() >= x.abs() {
            if y < 0.0 { Self::N } else { Self::S }
        } else if x > 0.0 {
            Self::E
        } else {
            Self::W
        }
    }

    /// The two triangles of a tile that lie toward a diagonal direction, or the one toward a cardinal one.
    pub fn toward(d: Dir8) -> &'static [Self] {
        match d {
            Dir8::N => &[Self::N],
            Dir8::NE => &[Self::N, Self::E],
            Dir8::E => &[Self::E],
            Dir8::SE => &[Self::E, Self::S],
            Dir8::S => &[Self::S],
            Dir8::SW => &[Self::S, Self::W],
            Dir8::W => &[Self::W],
            Dir8::NW => &[Self::W, Self::N],
        }
    }

    /// The three triangles sharing a side with this one: two in the same tile, one across the tile's side.
    pub fn neighbours(self, p: Point) -> [(Point, Self); 3] {
        let k = self as usize;
        [
            (p, Self::ALL[(k + 1) % 4]),
            (p, Self::ALL[(k + 3) % 4]),
            (p.step(self.side()), Self::ALL[(k + 2) % 4]),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_mutual() {
        let p = Point::new(3, 7);
        for t in Tri::ALL {
            for (q, u) in t.neighbours(p) {
                assert!(u.neighbours(q).contains(&(p, t)));
            }
        }
    }

    #[test]
    fn directions_turn_and_face() {
        for d in Dir8::ALL {
            assert_eq!(d.opposite().opposite(), d);
            assert_eq!(d.apart(d.opposite()), 4);
            assert_eq!(d.turn(1).apart(d), 1);
            let (x, y) = d.delta();
            assert_eq!(d.opposite().delta(), (-x, -y));
        }
        assert_eq!(Tri::at(0.5, 0.1), Tri::N);
        assert_eq!(Tri::at(0.9, 0.5), Tri::E);
    }
}
