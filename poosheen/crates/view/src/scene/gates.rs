//! Town gates belong to the wall's drawing. Keep only the pieces whose gates have changed.

use super::Scene;
use crate::frame::CHUNK;
use crate::held::key;
use crate::looks::Looks;
use content::Content;
use core_::{Building, Point};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A wall can be drawn in more than one chunk. Give each such chunk a name that depends only on
/// the gates of the walls it shows, so opening the same gate again reuses the original pictures.
pub(super) fn patches(
    content: &Content,
    walls: &BTreeMap<usize, Building>,
) -> Option<Arc<BTreeMap<Point, u64>>> {
    if walls.is_empty() {
        return None;
    }
    let mut out = BTreeMap::new();
    for (&index, wall) in walls {
        let kinds = wall
            .stands
            .iter()
            .filter_map(|s| s.gate.map(|g| u64::from(g.kind.closed())));
        let state = key(std::iter::once(index as u64).chain(kinds));
        // Include the overhang on either side and above, as in Looks::rows.
        let across = |v: i32| v.div_euclid(CHUNK);
        let left = across(wall.at.x - 1);
        let right = across(wall.at.x + i32::from(wall.w));
        let top = across(wall.at.y - Looks::height(content, wall));
        let bottom = across(wall.at.y + i32::from(wall.h));
        for y in top..=bottom {
            for x in left..=right {
                let v = out.entry(Point::new(x, y)).or_insert(0);
                *v = key([*v, state]);
            }
        }
    }
    Some(Arc::new(out))
}

impl Scene {
    /// The wall and threshold under a pixel of the opening or its timber leaves. The feet of the
    /// leaves stand in the street tile and the tops are drawn up to a storey above it.
    pub(crate) fn gate_under(&self, at: Point) -> Option<(usize, Point, bool)> {
        let px = self.studio.art.px();
        let tile = Point::new(at.x.div_euclid(px), at.y.div_euclid(px));
        let walls = self.area().buildings.iter().enumerate().rev();
        for (index, b) in walls {
            let x = tile.x - b.at.x;
            if b.stands.is_empty() || !(0..i32::from(b.w)).contains(&x) {
                continue;
            }
            let b = self.rig.gates.get(&index).unwrap_or(b);
            for y in ((tile.y - b.at.y).max(0)..i32::from(b.h)).rev() {
                let row = b.at.y + y;
                let Some(gate) = b
                    .stand(x, y)
                    .gate
                    .filter(|g| g.row && g.kind.toggled().is_some())
                else {
                    continue;
                };
                let shell = self.content.shells.iter().nth(usize::from(b.shell));
                let high = shell.map_or(2.0, |(_, _, s)| s.storey_of(b.w, b.h, b.floors));
                if row * px - at.y <= (high * px as f32).round() as i32 {
                    return Some((index, Point::new(tile.x, row), gate.kind.closed()));
                }
            }
        }
        None
    }

    /// A single gate may cross a join between two independently drawn buildings.
    pub(crate) fn toggle_gate(&mut self, at: Point) -> bool {
        let walls = &self.world.areas[self.index].buildings;
        let gate = walls.iter().rev().find_map(|b| {
            let gate = b.stand(at.x - b.at.x, at.y - b.at.y).gate?;
            (gate.row && gate.kind.toggled().is_some()).then_some(gate)
        });
        let Some(gate) = gate else { return false };
        let start = at.x - i32::from(gate.at);
        let end = start + i32::from(gate.wide.max(1));
        for (index, b) in walls.iter().enumerate() {
            let y = at.y - b.at.y;
            if b.stands.is_empty() || !(0..i32::from(b.h)).contains(&y) {
                continue;
            }
            let w = i32::from(b.w);
            for x in (start - b.at.x).max(0)..(end - b.at.x).min(w) {
                let Some(g) = b.stand(x, y).gate else {
                    continue;
                };
                if !g.row || g.kind != gate.kind || b.at.x + x - i32::from(g.at) != start {
                    continue;
                }
                let wall = self.rig.gates.entry(index).or_insert_with(|| b.clone());
                let k = (y * w + x) as usize;
                if let Some(g) = &mut wall.stands[k].gate
                    && let Some(kind) = g.kind.toggled()
                {
                    g.kind = kind;
                    wall.cells[k] = if kind.closed() { 15 } else { 0 };
                }
            }
            if self.rig.gates.get(&index) == Some(b) {
                self.rig.gates.remove(&index);
            }
        }
        self.patches = patches(&self.content, &self.rig.gates);
        self.blocked = None;
        true
    }
}

#[test]
fn closing_and_reopening_a_freestanding_gate_changes_the_route() {
    use crate::scene::Studio;
    use core_::{Area, AreaKind, Cell, Form, Gate, Opening, Stand, Tile, World};

    let content = Arc::new(Content::embedded().unwrap());
    let mut area = Area::new("road", AreaKind::Surface, 5, 5);
    area.tiles.fill(Tile::all(Cell {
        form: Form::Floor,
        ..Cell::default()
    }));
    let mut wall = Building {
        shell: content.shells.find("town_wall").unwrap().index,
        at: Point::new(0, 2),
        w: 5,
        h: 1,
        floors: 1,
        cells: vec![15, 0, 0, 15, 15],
        doors: vec![],
        level: 0,
        family: 1,
        seed: 7,
        ruin: 0,
        stands: vec![
            Stand {
                walk: [144; 2],
                ..Stand::default()
            };
            5
        ],
    };
    for stand in &mut wall.stands[1..3] {
        stand.gate = Some(Gate {
            kind: Opening::Freestanding,
            row: true,
            ..Gate::default()
        });
    }
    area.buildings.push(wall);
    core_::join(&mut area.buildings);
    let world = Arc::new(World {
        areas: vec![area],
        ..World::default()
    });
    let studio = Studio::patient(Arc::new(Looks::new(content.clone(), 16)));
    let mut scene = Scene::new(world, 0, studio, content);
    let through = |s: &mut Scene| s.way_to(Point::new(2, 1), |p| p.y == 3).is_some();
    assert!(through(&mut scene));
    assert!(scene.toggle_gate(Point::new(1, 2)));
    assert!(!through(&mut scene));
    assert!(scene.toggle_gate(Point::new(2, 2)));
    assert!(through(&mut scene));
    assert!(scene.rig.gates.is_empty());
}
