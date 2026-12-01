//! Port of the map pins of `demo/src/render/objects.ts` (`drawPin` and its helpers): the crisp 2D
//! pins of the zoomed-out overlay drawn over the lit map.

use pcore::types::{GateKind, MapObject, ObjKind};
use render::objects::{pin_color, pin_rank};
use render::util::{shade, FONT};
use std::f64::consts::PI;
use web_sys::CanvasRenderingContext2d as C;

const TAU: f64 = PI * 2.0;

fn circle(c: &C, x: f64, y: f64, r: f64, fill: &str) {
    c.set_fill_style_str(fill);
    c.begin_path();
    let _ = c.arc(x, y, r, 0.0, TAU);
    c.fill();
}

fn arch(c: &C, x: f64, y: f64, w: f64, h: f64) {
    c.begin_path();
    c.move_to(x - w / 2.0, y);
    c.line_to(x - w / 2.0, y - h + w / 2.0);
    let _ = c.arc(x, y - h + w / 2.0, w / 2.0, PI, 0.0);
    c.line_to(x + w / 2.0, y);
    c.close_path();
}

fn pin_glyph(c: &C, o: &MapObject, x: f64, y: f64, r: f64) {
    c.set_fill_style_str("#1a1424");
    c.set_stroke_style_str("#1a1424");
    c.set_line_width((r * 0.22).max(1.0));
    match o.kind {
        ObjKind::Chest => {
            c.fill_rect(x - r * 0.5, y - r * 0.3, r, r * 0.65);
            c.set_fill_style_str("#fff3c0");
            c.fill_rect(x - r * 0.12, y - r * 0.12, r * 0.24, r * 0.24);
        }
        ObjKind::Entrance if o.is_launch_flower() => {
            for k in 0..5 {
                let a = f64::from(k) * TAU / 5.0;
                circle(c, x + r * 0.33 * libm::cos(a), y + r * 0.33 * libm::sin(a), r * 0.24, "#fff1df");
            }
            circle(c, x, y, r * 0.20, "#54273e");
        }
        ObjKind::Entrance | ObjKind::Stairs => {
            arch(c, x, y + r * 0.5, r * 0.75, r * 1.0);
            c.fill();
        }
        ObjKind::Boss => {
            circle(c, x, y - r * 0.1, r * 0.55, "#fff");
            circle(c, x - r * 0.2, y - r * 0.12, r * 0.15, "#1a1424");
            circle(c, x + r * 0.2, y - r * 0.12, r * 0.15, "#1a1424");
            c.set_fill_style_str("#fff");
            c.fill_rect(x - r * 0.28, y + r * 0.25, r * 0.56, r * 0.25);
        }
        ObjKind::Start => {
            c.set_fill_style_str("#1a1424");
            c.begin_path();
            for i in 0..10 {
                let a = -PI / 2.0 + (f64::from(i) * PI) / 5.0;
                let rad = if i % 2 == 1 { r * 0.3 } else { r * 0.7 };
                c.line_to(x + libm::cos(a) * rad, y + libm::sin(a) * rad);
            }
            c.close_path();
            c.fill();
        }
        ObjKind::Npc => {
            if let Some(icon) = o.icon.as_deref().filter(|s| !s.is_empty()) {
                c.set_font(&format!("700 {}px {}", (r * 1.25 + 0.5).floor(), FONT));
                c.set_text_align("center");
                c.set_text_baseline("middle");
                let _ = c.fill_text(icon, x, y + r * 0.06);
            } else {
                circle(c, x, y, r * 0.35, "#1a1424");
            }
        }
        ObjKind::Gate => {
            let g = o.gate;
            if g == Some(GateKind::Locked) || g == Some(GateKind::Bossdoor) {
                circle(c, x, y - r * 0.15, r * 0.25, "#1a1424");
                c.fill_rect(x - r * 0.1, y - r * 0.1, r * 0.2, r * 0.45);
            } else if g == Some(GateKind::Seal) || g == Some(GateKind::Portal) {
                c.begin_path();
                let _ = c.arc(x, y, r * 0.45, 0.0, TAU);
                c.stroke();
            } else {
                c.begin_path();
                c.move_to(x - r * 0.45, y);
                c.line_to(x + r * 0.45, y);
                c.stroke();
            }
        }
        _ => {}
    }
}

/// Teardrop pin pointing at (x,y). r = head radius in px.
pub fn draw_pin(c: &C, o: &MapObject, x: f64, y: f64, r: f64, done: bool) {
    let col = pin_color(o);
    let rank = pin_rank(o);
    if rank == 0.0 {
        circle(c, x, y, r * 0.5 + 1.0, "rgba(10,8,20,0.7)");
        circle(c, x, y, r * 0.5, if done { "rgba(180,180,180,0.6)" } else { col });
        return;
    }
    let hy = y - r * 1.55;
    c.set_fill_style_str("rgba(6,4,14,0.45)");
    c.begin_path();
    let _ = c.ellipse(x + 1.0, y + 1.0, r * 0.55, r * 0.22, 0.0, 0.0, TAU);
    c.fill();
    c.begin_path();
    c.move_to(x, y);
    let _ = c.arc(x, hy, r, PI * 0.7, PI * 2.3);
    c.close_path();
    c.set_fill_style_str("rgba(10,8,20,0.85)");
    c.set_line_width(3.0);
    c.set_stroke_style_str("rgba(10,8,20,0.85)");
    c.stroke();
    if done {
        c.set_fill_style_str(&shade(col, -0.45, 1.0));
    } else {
        c.set_fill_style_str(col);
    }
    c.fill();
    c.set_fill_style_str("rgba(255,255,255,0.35)");
    c.begin_path();
    let _ = c.arc(x - r * 0.3, hy - r * 0.35, r * 0.3, 0.0, TAU);
    c.fill();
    if r >= 5.0 {
        pin_glyph(c, o, x, hy, r);
    }
    if done {
        c.set_stroke_style_str("rgba(255,255,255,0.8)");
        c.set_line_width(1.5);
        c.begin_path();
        c.move_to(x - r * 0.4, hy);
        c.line_to(x - r * 0.1, hy + r * 0.3);
        c.line_to(x + r * 0.45, hy - r * 0.35);
        c.stroke();
    }
}
