//! Port of `demo/src/ui/tab.ts`, plus `PanelCallbacks` of `panels.ts`.

use super::shared::{Index, Sel};
use canon::serde_json::Value;
use pcore::types::World;
use pcore::view::WorldState;
use render::graphics::GraphicsSettings;
use std::rc::Rc;
use web_sys::{Element, HtmlElement};

pub type Progress = Box<dyn Fn(f64, f64, f64)>;

pub trait PanelCallbacks {
    /// user clicked something that lives in a zone: move the map camera there (main switches dimension if needed)
    fn focus_loc(&self, loc: &str);
    /// user picked a sphere in the playthrough list
    fn set_sphere(&self, k: f64);
    /// run generateWorld on many seeds and report (`done` settles the promise: Some(message) where it rejects)
    fn run_batch(&self, n: f64, on_progress: Progress, done: Box<dyn FnOnce(Option<String>)>);
    /// the user changed settings. main normalises them, regenerates the same seed and calls setWorld().
    fn change_settings(&self, next: Value);
    /// graphics changed. Applied live to the map; does NOT regenerate the world.
    fn change_graphics(&self, next: GraphicsSettings);
}

#[derive(Clone)]
pub struct TabCtx {
    pub world: Rc<World>,
    pub state: Rc<WorldState>,
    pub ix: Rc<Index>,
    pub cb: Rc<dyn PanelCallbacks>,
    /// ask the panel to re-render this tab (after a local toggle)
    pub rerender: Rc<dyn Fn()>,
    /// switch the panel to another tab
    pub go_tab: Rc<dyn Fn(&str)>,
}

pub trait TabView {
    /// content root, mounted into the scrolling tab body
    fn el(&self) -> HtmlElement;
    /// fixed header shown above the scrolling body (never scrolls)
    fn head(&self) -> Option<HtmlElement> {
        None
    }
    /// built once and synced in place: rendered on every world/state even when hidden, scroll never reset
    fn keep_scroll(&self) -> bool {
        false
    }
    fn render(&self, ctx: &TabCtx);
    /// elements that relate to the selection, in priority order (first is scrolled to)
    fn match_sel(&self, sel: &Sel, ctx: &TabCtx) -> Vec<Element>;
    /// before matching: make sure the matches are visible (expand collapsed rows); None where the tab has no reveal
    fn reveal(&self, _sel: &Sel, _ctx: &TabCtx) -> Option<bool> {
        None
    }
    /// after a sphere change: element to bring into view (None where the tab has no onState)
    fn on_state(&self, _ctx: &TabCtx) -> Option<Element> {
        None
    }
    /// only the time of day changed (same world, same sphere): update time-dependent bits in place
    fn on_time(&self, _ctx: &TabCtx) {}
    fn destroy(&self) {}
}
