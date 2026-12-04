//! The compact byte form of a [`Layer`]: a header, the distinct recipes, then
//! one varint recipe id per cell. PTL5 optionally stores geography regions and
//! carries the run-length coded surface currents before the regions and overview.
//! PTL4 carries regions, PTL3 an overview, and PTL2 only tile recipes and IDs.
//! None of the per-cell metadata adds textures. Small integers are LEB128 varints (zigzag
//! when signed); a contact's numbers are integers in practice and are written
//! as such, with an exact fallback for any other value.
use super::{Art, Layer, Recipe, Regions};
use crate::geometry::{Contact, Edge, Ground, Tile};
use crate::Sector;

const MAGIC: &[u8; 4] = b"PTL2";

fn uvar(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn ivar(out: &mut Vec<u8>, v: i64) {
    uvar(out, ((v << 1) ^ (v >> 63)) as u64);
}

fn num(out: &mut Vec<u8>, v: f64) {
    if v.fract() == 0.0 && v.abs() < (1u64 << 40) as f64 && !(v == 0.0 && v.is_sign_negative()) {
        ivar(out, (v as i64) << 1);
    } else {
        uvar(out, 1);
        out.extend_from_slice(&v.to_bits().to_le_bytes());
    }
}

fn sector(out: &mut Vec<u8>, s: &Sector) {
    out.push(s.wall as u8 | (s.joined_top as u8) << 1 | (s.joined_bottom as u8) << 2);
    ivar(out, s.level as i64);
    if s.wall {
        out.push(((s.nx + 1) | (s.ny + 1) << 2) as u8);
        ivar(out, s.offset as i64);
        ivar(out, s.depth as i64);
    }
}

pub fn write_recipe(out: &mut Vec<u8>, r: &Recipe) {
    let t = &r.tile;
    for s in &t.sectors {
        sector(out, s);
    }
    out.push((t.low == Ground::Sand) as u8 | (t.variant & 3) << 1 | (t.corners & 15) << 3 | (u8::from(r.stairs.is_some()) << 7));
    if let Some(axis) = r.stairs {
        let code = super::stairs::DIRECTIONS.iter().position(|&n| n == axis).expect("valid stair axis");
        uvar(out, 513 + code as u64 + 8 * u64::from(r.flight_edges & 15));
    }
    uvar(out, t.contacts.len() as u64);
    for c in &t.contacts {
        out.push(c.axis);
        ivar(out, c.level as i64);
        for v in [c.line, c.slope, c.lo, c.hi] {
            num(out, v);
        }
    }
    uvar(out, t.borders.len() as u64);
    for e in &t.borders {
        ivar(out, e.ax as i64);
        ivar(out, e.ay as i64);
        out.push(((e.dx + 1) | (e.dy + 1) << 2) as u8 | (e.top as u8) << 4 | ((e.material == Ground::Sand) as u8) << 5);
        ivar(out, e.level as i64);
    }
    let a = &r.art;
    out.extend_from_slice(&a.edges);
    out.push(a.dir | a.impact << 3 | (a.has_water as u8) << 7);
    uvar(out, a.pool as u64);
    out.push(a.bank | u8::from(a.boulder) << 5 | (u8::from(a.land_levels.is_some()) << 6) | if a.pattern != 0 { 128 } else { 0 });
    if a.pattern != 0 { out.push(a.pattern); }
    if let Some(levels) = a.land_levels { for level in levels { ivar(out, i64::from(level)); } }
    out.push((a.boundary & 15) | ((a.tint + 5) as u8) << 4);
}

pub fn encode(layer: &Layer) -> Vec<u8> {
    let magic = if !layer.surface_current.is_empty() {
        b"PTL5"
    } else {
        match (&layer.regions, layer.overview.is_empty()) {
            (Some(_), _) => b"PTL4",
            (None, true) => MAGIC,
            (None, false) => b"PTL3",
        }
    };
    let mut out = magic.to_vec();
    uvar(&mut out, layer.w as u64);
    uvar(&mut out, layer.h as u64);
    uvar(&mut out, layer.recipes.len() as u64);
    for r in &layer.recipes {
        write_recipe(&mut out, r);
    }
    for &id in &layer.ids {
        uvar(&mut out, id as u64);
    }
    if !layer.surface_current.is_empty() {
        out.push(layer.regions.is_some() as u8);
        let mut cells = layer.surface_current.iter().peekable();
        while let Some(&v) = cells.next() {
            let mut run = 1u64;
            while cells.next_if_eq(&&v).is_some() { run += 1; }
            uvar(&mut out, ((run - 1) << 4) | u64::from(v));
        }
    }
    if let Some(r) = &layer.regions {
        uvar(&mut out, r.names.len() as u64);
        for name in &r.names {
            uvar(&mut out, name.len() as u64);
            out.extend_from_slice(name.as_bytes());
        }
        // runs of one region along the rows
        let mut cells = r.id.iter().peekable();
        while let Some(&id) = cells.next() {
            let mut run = 1u64;
            while cells.next_if_eq(&&id).is_some() {
                run += 1;
            }
            uvar(&mut out, u64::from(id));
            uvar(&mut out, run);
        }
    }
    out.extend_from_slice(layer.overview.as_flattened());
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, String> {
        let b = *self.bytes.get(self.at).ok_or_else(|| format!("terrain layer: truncated at byte {}", self.at))?;
        self.at += 1;
        Ok(b)
    }
    fn uvar(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            v |= ((b & 0x7f) as u64) << shift;
            if b < 0x80 {
                return Ok(v);
            }
        }
        Err(format!("terrain layer: bad varint at byte {}", self.at))
    }
    fn ivar(&mut self) -> Result<i64, String> {
        let v = self.uvar()?;
        Ok((v >> 1) as i64 ^ -((v & 1) as i64))
    }
    fn int(&mut self) -> Result<i32, String> {
        i32::try_from(self.ivar()?).map_err(|_| format!("terrain layer: integer out of range at byte {}", self.at))
    }
    fn num(&mut self) -> Result<f64, String> {
        let v = self.ivar()?;
        if v & 1 == 0 {
            return Ok((v >> 1) as f64);
        }
        let mut b = [0u8; 8];
        for x in &mut b {
            *x = self.byte()?;
        }
        Ok(f64::from_bits(u64::from_le_bytes(b)))
    }
    fn len(&mut self, limit: usize) -> Result<usize, String> {
        let n = self.uvar()?;
        if n > limit as u64 {
            return Err(format!("terrain layer: count {n} exceeds the {limit} left at byte {}", self.at));
        }
        Ok(n as usize)
    }
    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }
    fn regions(&mut self, cells: usize) -> Result<Regions, String> {
        let n = self.len(self.left())?;
        let mut names = Vec::with_capacity(n);
        for _ in 0..n {
            let len = self.len(self.left())?;
            let name =
                std::str::from_utf8(&self.bytes[self.at..self.at + len]).map_err(|_| format!("terrain layer: region name at byte {} is not UTF-8", self.at))?;
            names.push(name.to_string());
            self.at += len;
        }
        let mut id = Vec::with_capacity(cells);
        while id.len() < cells {
            let region = u32::try_from(self.uvar()?).map_err(|_| "terrain layer: region id out of range".to_string())?;
            if !names.is_empty() && region as usize >= names.len() {
                return Err(format!("terrain layer: region {region} of {}", names.len()));
            }
            let run = self.len(cells - id.len())?;
            if run == 0 {
                return Err(format!("terrain layer: empty region run at byte {}", self.at));
            }
            id.resize(id.len() + run, region);
        }
        Ok(Regions { id, names })
    }
    fn sector(&mut self) -> Result<Sector, String> {
        let flags = self.byte()?;
        let mut s = Sector { wall: flags & 1 != 0, joined_top: flags & 2 != 0, joined_bottom: flags & 4 != 0, level: self.int()?, ..Sector::default() };
        if s.wall {
            let n = self.byte()? as i32;
            s.nx = (n & 3) - 1;
            s.ny = (n >> 2 & 3) - 1;
            s.offset = self.int()?;
            s.depth = self.int()?;
            if s.depth == 0 {
                return Err("terrain layer: a wall without depth".into());
            }
        }
        Ok(s)
    }
    fn recipe(&mut self, legacy: &mut bool) -> Result<Recipe, String> {
        let sectors = [self.sector()?, self.sector()?, self.sector()?, self.sector()?];
        let packed = self.byte()?;
        // Former 3×3 passage masks used bit 4 for the crossing itself.
        let mask = if packed & 128 != 0 { self.len(513 + 8 * 16 - 1)? } else { 0 };
        *legacy |= (1..=512).contains(&mask);
        let flight_edges = if mask > 512 { ((mask - 513) / 8) as u8 } else { 0 };
        let stairs = if mask > 512 {
            Some(super::stairs::DIRECTIONS[(mask - 513) % 8])
        } else {
            // Old saves only marked the footprint. Refit the entire flight after reading the map.
            ((mask == 512 || mask & 16 != 0) && sectors.iter().any(|s| s.wall)).then_some((0, -1))
        };
        let mut tile = Tile {
            sectors,
            low: if packed & 1 != 0 { Ground::Sand } else { Ground::Grass },
            variant: packed >> 1 & 3,
            corners: packed >> 3 & 15,
            contacts: Vec::new(),
            borders: Vec::new(),
        };
        let n = self.len(self.left())?;
        for _ in 0..n {
            let axis = self.byte()?;
            let level = self.int()?;
            let [line, slope, lo, hi] = [self.num()?, self.num()?, self.num()?, self.num()?];
            tile.contacts.push(Contact { axis, line, slope, level, lo, hi });
        }
        let n = self.len(self.left())?;
        for _ in 0..n {
            let (ax, ay) = (self.int()?, self.int()?);
            let b = self.byte()? as i32;
            tile.borders.push(Edge {
                ax,
                ay,
                dx: (b & 3) - 1,
                dy: (b >> 2 & 3) - 1,
                top: b & 16 != 0,
                material: if b & 32 != 0 { Ground::Sand } else { Ground::Grass },
                level: self.int()?,
            });
        }
        let mut edges = [0u8; 9];
        for e in &mut edges {
            *e = self.byte()?;
        }
        let packed = self.byte()?;
        let pool = u32::try_from(self.uvar()?).map_err(|_| "terrain layer: pool out of range".to_string())?;
        let bank_byte = self.byte()?;
        let bank = bank_byte & 31;
        let boulder = bank_byte & 32 != 0;
        if !(super::LAND_START..super::LAND_START + 8).contains(&bank) { return Err("terrain layer: invalid bank material".into()); }
        let pattern = if bank_byte & 128 != 0 { self.byte()? } else { 0 };
        let land_levels = if bank_byte & 64 != 0 {
            let mut levels = [-1; 9];
            for v in &mut levels { *v = self.int()?; }
            Some(levels)
        } else { None };
        let regions = self.byte()?;
        let tint = (regions >> 4) as i8 - 5;
        if tint > 5 {
            return Err("terrain layer: tint out of range".into());
        }
        if packed & 7 > 4 {
            return Err("terrain layer: water direction out of range".into());
        }
        let art = Art { edges, land_levels, pattern, dir: packed & 7, impact: packed >> 3 & 15, has_water: packed & 128 != 0, pool, bank, boundary: regions & 15, tint, boulder };
        Ok(Recipe { tile, art, stairs, flight_edges })
    }
}

pub fn decode(bytes: &[u8]) -> Result<Layer, String> {
    let with_current = bytes.starts_with(b"PTL5");
    let mut with_regions = bytes.starts_with(b"PTL4");
    let has_preview = bytes.starts_with(b"PTL3");
    if !with_current && !has_preview && !with_regions && !bytes.starts_with(MAGIC) {
        return Err("terrain layer: not a terrain layer".into());
    }
    let mut r = Reader { bytes, at: 4 };
    let w = r.uvar()? as usize;
    let h = r.uvar()? as usize;
    let cells = w.checked_mul(h).filter(|&n| n <= r.left()).ok_or("terrain layer: dimensions exceed the payload")?;
    let count = r.len(r.left())?;
    let mut recipes = Vec::with_capacity(count);
    let mut legacy = false;
    for _ in 0..count {
        recipes.push(r.recipe(&mut legacy)?);
    }
    let mut ids = Vec::with_capacity(cells);
    for _ in 0..cells {
        let id = r.uvar()?;
        if id >= count as u64 {
            return Err(format!("terrain layer: recipe {id} of {count}"));
        }
        ids.push(id as u32);
    }
    let mut surface_current = Vec::new();
    if with_current {
        with_regions = match r.byte()? { 0 => false, 1 => true, _ => return Err("terrain layer: invalid region flag".into()) };
        surface_current.reserve_exact(cells);
        while surface_current.len() < cells {
            let packed = r.uvar()?;
            let dir = (packed & 15) as u8;
            let run = 1 + (packed >> 4);
            if dir > 8 || run > (cells - surface_current.len()) as u64 {
                return Err("terrain layer: invalid surface current".into());
            }
            surface_current.resize(surface_current.len() + run as usize, dir);
        }
    }
    let regions = if with_regions { Some(r.regions(cells)?) } else { None };
    // A region or current layer has an overview when bytes remain.
    let has_preview = has_preview || ((with_regions || with_current) && r.left() != 0);
    let overview = if has_preview {
        let expected = count.checked_mul(4 * 4 * 3).ok_or("terrain layer: overview too large")?;
        if expected != r.left() {
            return Err("terrain layer: wrong overview size".into());
        }
        let preview = bytes[r.at..].as_chunks::<3>().0.to_vec();
        r.at += expected;
        if legacy { Vec::new() } else { preview }
    } else {
        Vec::new()
    };
    if r.left() != 0 {
        return Err(format!("terrain layer: {} trailing bytes", r.left()));
    }
    let mut layer = Layer { w, h, ids, recipes, overview, surface_current, regions };
    super::landscape::restore_landings(&mut layer);
    if legacy {
        let placed: Vec<_> = layer.ids.iter().map(|&id| layer.recipe(id as usize).stairs.is_some()).collect();
        layer.apply_stairs(&placed);
    }
    Ok(layer)
}
