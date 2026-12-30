//! How smoothly what moves does so: how many drawings its motion has. The more there are the smaller are its steps, and
//! it takes as long as ever. Fewer take less time to make and less room on the card.

use crate::frame::Piece;
use crate::render::Stats;
use content::{Content, Ref, Role, Thing};
use core_::wire::Wire;

/// How many times as many drawings as usual a motion has, in halves. With none at all it stands still.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Pace(u8);

impl Wire for Pace {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
    }
    fn get(from: &mut &[u8]) -> Option<Self> {
        u8::get(from).filter(|n| *n <= Self::MOST).map(Self)
    }
}

impl Pace {
    pub const USUAL: Self = Self(2);
    pub const STILL: Self = Self(0);
    /// Three times as many.
    const MOST: u8 = 6;

    /// The nearest there is. Only what is nothing stands still.
    pub fn new(times: f32) -> Self {
        let halves = libm::roundf(times * 2.0).clamp(0.0, f32::from(Self::MOST)) as u8;
        Self(if times > 0.0 { halves.max(1) } else { 0 })
    }

    pub fn times(self) -> f32 {
        f32::from(self.0.min(Self::MOST)) / 2.0
    }

    /// For names of pictures, where the usual one is nothing.
    pub(crate) const fn code(self) -> u32 {
        (self.0 as u32 + 5) % 7
    }

    pub(crate) const fn of(code: u32) -> Self {
        Self(((code + 2) % 7) as u8)
    }

    /// All others, the one with the most drawings first.
    pub(crate) fn others(self) -> impl Iterator<Item = Self> {
        (0..=Self::MOST).rev().map(Self).filter(move |p| *p != self)
    }
}

/// Sorts of things that move, from the least to look at to the most.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Mover {
    Clutter,
    /// Lamps, doors, water, items and all that does something.
    Works,
    Plants,
    /// People, whoever is with them, and animals.
    Folk,
    Enemies,
    Bosses,
}

impl Mover {
    pub(crate) fn acts(role: Role) -> Self {
        match role {
            Role::Hero | Role::Folk | Role::Critter => Self::Folk,
            Role::Enemy => Self::Enemies,
            Role::Miniboss | Role::Boss => Self::Bosses,
        }
    }

    pub(crate) fn of(t: &Thing) -> Self {
        let works = t.light.is_some()
            || t.lit.is_some()
            || t.beam.is_some()
            || t.gate.is_some()
            || t.mechanism.is_some()
            || t.aura.is_some()
            || t.holds.is_some()
            || t.refills.is_some()
            || t.item.is_some();
        match &t.actor {
            Some(a) => Self::acts(a.role),
            None if t.habitat.is_some() || t.tags.iter().any(|t| t.0 == "plant") => Self::Plants,
            None if works => Self::Works,
            None => Self::Clutter,
        }
    }

    pub(crate) fn grown(who: &core_::Grown) -> Self {
        const RANKS: [Role; 6] = [
            Role::Hero,
            Role::Folk,
            Role::Critter,
            Role::Enemy,
            Role::Miniboss,
            Role::Boss,
        ];
        RANKS
            .get(usize::from(who.rank))
            .copied()
            .map_or(Self::Folk, Self::acts)
    }

    /// What a thing of an area is, by its number: one of the content, or somebody grown for the world.
    pub fn find(content: &Content, grown: &[core_::Grown], thing: u16) -> Self {
        if let Some(i) = content.grown_of(thing) {
            return grown.get(i).map_or(Self::Folk, Self::grown);
        }
        if usize::from(thing) >= content.things.len() {
            return Self::Clutter;
        }
        Self::of(&content.things[Ref::new(thing)])
    }
}

/// The pace of each [`Mover`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Paces([Pace; 6]);

impl Default for Paces {
    fn default() -> Self {
        Self([Pace::USUAL; 6])
    }
}

impl Paces {
    /// `all` times what each has, from the least to look at to the most.
    pub fn new(all: f32, each: [f32; 6]) -> Self {
        Self(each.map(|e| Pace::new(all * e)))
    }

    pub const fn at(&self, m: Mover) -> Pace {
        self.0[m as usize]
    }

    /// Whether any has more drawings than usual.
    pub fn is_more(&self) -> bool {
        self.0.iter().any(|p| *p > Pace::USUAL)
    }

    /// Where there is no room for more: the usual number for the least to look at of those that have more.
    #[must_use]
    pub fn less(mut self) -> Self {
        if let Some(p) = self.0.iter_mut().find(|p| **p > Pace::USUAL) {
            *p = Pace::USUAL;
        }
        self
    }

    /// Something that differs for any two whose ground moves otherwise, and is nothing for the usual.
    pub(crate) fn ground(&self) -> u64 {
        let all = [Mover::Plants, Mover::Works].map(|m| u64::from(self.at(m).code()));
        all[0] | all[1] << 3
    }

    pub(crate) fn tile(&self, stirs: Option<tiles::Stirs>) -> Pace {
        match stirs {
            Some(tiles::Stirs::Growth) => self.at(Mover::Plants),
            Some(tiles::Stirs::Flow) => self.at(Mover::Works),
            None => Pace::USUAL,
        }
    }

    pub(crate) fn give(&self, piece: &mut Piece, stirs: Option<tiles::Stirs>) {
        piece.strip = piece.strip.paced(self.tile(stirs));
    }
}

/// Sees to it that there is room for as many drawings as were asked for. Where there is not, what is least to look at has
/// the usual number again, and that stays so until something else is asked for: else it would come and go.
#[derive(Default)]
pub struct Smooth {
    /// What was asked for, and of which world.
    of: (Paces, u64),
    now: Paces,
    /// Pictures since any of it changed.
    since: u32,
}

impl Smooth {
    /// Pictures after which it is known how much room something takes.
    const SETTLES: u32 = 90;

    pub fn now(&mut self, asked: Paces, realm: u64) -> Paces {
        if self.of != (asked, realm) {
            *self = Self {
                of: (asked, realm),
                now: asked,
                since: 0,
            };
        }
        self.now
    }

    /// Hears of a picture. Whether less will be asked for from now on.
    pub fn hear(&mut self, stats: &Stats) -> bool {
        self.since = self.since.saturating_add(1);
        let [used, most] = stats.filled;
        // Beyond that there may be no gap for a large one, and what comes into view needs some as well.
        let full = stats.tight || used * 4 > most * 3;
        if !full || !self.now.is_more() || self.since < Self::SETTLES {
            return false;
        }
        self.now = self.now.less();
        self.since = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::StripId;

    #[test]
    fn a_name_keeps_its_pace_and_all_else() {
        for id in [7, crate::Things::IDS + 90_000] {
            let id = StripId(id);
            for halves in 0..=Pace::MOST {
                let p = Pace(halves);
                assert_eq!(Pace::new(p.times()), p);
                assert_eq!(Pace::of(p.code()), p);
                let other = id.mirrored().paced(p);
                assert_eq!((other.pace(), other.is_mirrored()), (p, true));
                assert_eq!((other.bare(), other.upright()), (id, id.paced(p)));
                assert_eq!(p.others().count(), usize::from(Pace::MOST));
            }
            assert_eq!(id.paced(Pace::USUAL), id);
        }
        assert_eq!(Pace::new(0.1), Pace(1), "that is not still");
    }

    #[test]
    fn what_is_least_to_look_at_gives_way_first() {
        let mut p = Paces::new(2.0, [0.0, 1.0, 0.5, 1.0, 1.0, 1.5]);
        let mut left = Vec::new();
        while p.is_more() {
            left.push(p.0.map(|p| p.0));
            p = p.less();
        }
        let ends = [0, 2, 2, 2, 2, 2];
        assert_eq!((left[0], left.len()), ([0, 4, 2, 4, 4, 6], 4));
        assert_eq!(p.0.map(|p| p.0), ends);
    }

    #[test]
    fn where_there_is_no_room_it_gets_less_step_by_step_and_stays_so() {
        let asked = Paces::new(3.0, [1.0; 6]);
        let mut s = Smooth::default();
        let stats = |used| Stats {
            filled: [used, 100],
            ..Stats::default()
        };
        let mut run = |used: u64, pictures: u32| {
            let less = (0..pictures).filter(|_| s.hear(&stats(used))).count();
            (less, s.now(asked, 1))
        };
        run(0, 1);
        assert_eq!(run(70, 500), (0, asked));
        assert_eq!(run(80, 60), (1, asked.less()));
        assert_eq!(run(10, 5000), (0, asked.less()), "it does not come and go");
        assert_eq!(run(99, 5000).1, Paces::default());
        // Somebody chose something, or it is another world.
        assert_eq!(s.now(asked, 2), asked);
    }
}
