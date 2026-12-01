//! One detail request at a time. The page keeps displaying the overview until a chunk's
//! rectangles have been uploaded, then draws its instances once into the normal GL cache.
use crate::bake_ahead::{pool, then};
use gl::chunk::Scene;
use gl::engine::ChunkSource;
use gl::sources::{ChunkStep, InstBuf, Layout, TileRect, WallUpload, FLOATS};
use js_sys::{Array, DataView, Float32Array, Uint8Array};
use pcore::types::Dimension;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use wasm_bindgen::{JsCast, JsValue};

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
}

#[wasm_bindgen::prelude::wasm_bindgen]
pub fn worker_chunk(scene: &[u8], seed: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> Result<Vec<u8>, JsValue> {
    SCENE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if !scene.is_empty() {
            *slot = Some(Scene::decode(scene).map_err(|e| JsValue::from_str(&e))?);
        }
        let scene = slot.as_mut().ok_or("missing chunk scene")?;
        Ok(scene.build(seed, render::compose::TileRect { x0, y0, x1, y1 }))
    })
}

struct Reply {
    data: Uint8Array,
    words: DataView,
    instances: u32,
    offset: u32,
}

impl Reply {
    fn new(data: Uint8Array) -> Self {
        let words = DataView::new(&data.buffer(), data.byte_offset() as usize, data.length() as usize);
        let instances = words.get_uint32_endian(0, true);
        Self { data, words, instances, offset: 4 + instances * FLOATS as u32 * 4 }
    }

    fn upload(&mut self, out: &mut InstBuf) -> ChunkStep {
        let start = self.offset;
        let mut walls = vec![];
        while self.offset < self.data.length() && walls.len() < 4 {
            let [x, y, w, h] = [0, 4, 8, 12].map(|off| self.words.get_uint32_endian((self.offset + off) as usize, true));
            if !walls.is_empty() && self.offset - start + w * h * 16 > 512 * 1024 { break; }
            self.offset += 16;
            let layers = [4, 4, 4, 2, 2].map(|bpp| {
                let from = self.offset;
                self.offset += w * h * bpp;
                self.data.subarray(from, self.offset)
            });
            walls.push(WallUpload { x: x as i32, y: y as i32, w: w as i32, h: h as i32, layers });
        }
        let ready = self.offset == self.data.length();
        if ready {
            let length = self.instances * FLOATS as u32;
            let floats = Float32Array::new_with_byte_offset_and_length(&self.data.buffer(), self.data.byte_offset() + 4, length);
            out.f.resize(length as usize, 0.0);
            floats.copy_to(&mut out.f);
            out.n = self.instances as usize;
        }
        ChunkStep { ready, walls }
    }
}

enum Work {
    Idle,
    Waiting,
    Ready(Reply),
    Failed,
}

pub struct Chunks {
    work: Rc<RefCell<Work>>,
    // The renderer makes a fresh layout when its world, wall shape, resolution or GL context changes.
    layout: Weak<Layout>,
    key: Option<(i64, i64)>,
}

impl Default for Chunks {
    fn default() -> Self {
        Self { work: Rc::new(RefCell::new(Work::Idle)), layout: Weak::new(), key: None }
    }
}

impl ChunkSource for Chunks {
    fn active(&self, lay: &Rc<Layout>) -> Option<(i64, i64)> {
        if self.layout.ptr_eq(&Rc::downgrade(lay)) { self.key } else { None }
    }

    fn step(&mut self, key: (i64, i64), dim: &Dimension, lay: &Rc<Layout>, sheet: &bake::AssetSheet, seed: f64, rect: &TileRect, out: &mut InstBuf) -> Option<ChunkStep> {
        let pending = || Some(ChunkStep { ready: false, walls: vec![] });
        let (call, size) = pool()?;
        let same_scene = self.layout.ptr_eq(&Rc::downgrade(lay));
        {
            let mut work = self.work.borrow_mut();
            match &mut *work {
                Work::Failed => return None,
                Work::Waiting => return pending(),
                Work::Ready(reply) if same_scene && self.key == Some(key) => {
                    let step = reply.upload(out);
                    if step.ready { *work = Work::Idle; self.key = None; }
                    return Some(step);
                }
                // A pan or a new scene superseded this result. Its scratch atlas is self-contained.
                Work::Ready(_) | Work::Idle => {}
            }
        }
        let args = Array::new();
        let data = if same_scene { vec![] } else { Scene::encode(dim, lay, sheet) };
        args.push(&Uint8Array::from(data.as_slice()));
        for value in [seed, rect.x0, rect.y0, rect.x1, rect.y1] { args.push(&value.into()); }
        let sent = call.call3(&JsValue::NULL, &((size - 1) as u32).into(), &"worker_chunk".into(), &args)
            .ok().and_then(|v| v.dyn_into::<js_sys::Promise>().ok());
        let Some(p) = sent else {
            *self.work.borrow_mut() = Work::Failed;
            return None;
        };
        self.layout = Rc::downgrade(lay);
        self.key = Some(key);
        *self.work.borrow_mut() = Work::Waiting;
        let ok = self.work.clone();
        let err = self.work.clone();
        then(&p, move |v| {
            *ok.borrow_mut() = match v.dyn_into::<Uint8Array>() {
                Ok(data) => Work::Ready(Reply::new(data)),
                Err(e) => {
                    web_sys::console::warn_1(&e);
                    Work::Failed
                }
            };
        }, move || *err.borrow_mut() = Work::Failed);
        pending()
    }
}
