//! The info card's traversal moves (`content::moves`): starting a move from its anchor, aiming one
//! at an anchor it lands on, and empty ground a move is aimed from on foot.
use crate::app::{esc, App};
use crate::dom;
use content::{MoveId, MOVES};
use gen::reach::holds;
use pcore::types::MapObject;
use wasm_bindgen::JsCast;
use web_sys::Element;

/// What the info card of an object offers for moves.
pub(crate) struct CardMoves {
    /// the move that starts from this object
    pub launch: Option<MoveId>,
    /// the move that lands on this object from where the player stands, and where it starts
    into: Option<(MoveId, (f64, f64))>,
    /// the button for `into`
    pub hook: String,
    /// why no move reaches this object
    pub hint: String,
}

impl App {
    /// The moves the info card of `o` offers.
    pub(crate) fn card_moves(&self, o: &MapObject) -> CardMoves {
        let launch = MOVES.iter().find(|mv| holds(o, mv.from)).map(|mv| mv.id);
        let into = self.map.player_move_into(o);
        let hook = into.map_or(String::new(), |(mv, _)| Self::move_button(mv, &format!("{} into this {}", mv.def().name, o.label.to_lowercase()), false));
        let hint = match MOVES.iter().find(|mv| holds(o, mv.lands)) {
            Some(mv) if into.is_none() => format!("Select nearby ground to aim the {} at this {}.", mv.name, o.label.to_lowercase()),
            _ => String::new(),
        };
        CardMoves { launch, into, hook, hint }
    }

    /// Wire the move buttons of the card shown for `o`.
    pub(crate) fn wire_card_moves(&self, o: &MapObject, m: &CardMoves) {
        if let (Some((mv, from)), Ok(Some(button))) = (m.into, self.info.query_selector(".move[data-move]")) {
            self.update_moves();
            let (to, me) = ((o.x, o.y), self.me.clone());
            dom::listen(&button, "click", move |_| {
                if let Some(a) = me.upgrade() {
                    a.map.aim(from, mv);
                    if let Some(crate::map_state::AimPick::Entered(anchor)) = a.map.land_at(Some(to)) {
                        if let Ok(Some(hook)) = a.info.query_selector(".move[data-move]") { hook.remove(); }
                        a.enter_anchor(&anchor);
                    }
                }
            });
        }
        if let (Some(mv), Ok(Some(button))) = (m.launch, self.info.query_selector(".go")) {
            let (from, me) = ((o.x, o.y), self.me.clone());
            dom::listen(&button, "click", move |_| {
                if let Some(a) = me.upgrade() { a.start_move(from, mv); }
            });
        }
    }

    /// A move button works only once the playthrough has what the move needs; an aim of a move
    /// that is no longer owned is called off.
    pub(crate) fn update_moves(&self) {
        let Ok(buttons) = self.info.query_selector_all(".move[data-move]") else { return };
        for k in 0..buttons.length() {
            let Some(button) = buttons.item(k) else { continue };
            let Some(mv) = button.unchecked_ref::<Element>().get_attribute("data-move").and_then(|m| MoveId::from_name(&m)) else { continue };
            let need = mv.def().needs;
            let owned = need.is_none_or(|item| self.state().inv.get(item.name()).copied().unwrap_or(0.0) > 0.0);
            button.unchecked_ref::<web_sys::HtmlButtonElement>().set_disabled(!owned);
            if let (false, Some(item)) = (owned, need) {
                if self.map.cancel_aim(Some(mv)) {
                    if let Ok(Some(hint)) = self.info.query_selector(".aim-hint") {
                        hint.set_text_content(Some(&format!("Collect the {} in the playthrough to use it here.", item.def().name)));
                    }
                }
            }
        }
    }

    /// The button of a move, disabled until the playthrough has what it needs.
    fn move_button(mv: MoveId, text: &str, primary: bool) -> String {
        let title = mv.def().needs.map_or(String::new(), |item| format!(" title=\"Requires the {} in this playthrough step\"", esc(item.def().name)));
        format!("<button type=\"button\" class=\"btn small{} move\" data-move=\"{}\"{title}>{}</button>", if primary { " primary" } else { "" }, mv.name(), esc(text))
    }

    /// Aim `mv` from `from`, saying how.
    fn start_move(&self, from: (f64, f64), mv: MoveId) {
        self.map.aim(from, mv);
        if let Ok(Some(hint)) = self.info.query_selector(".aim-hint") {
            hint.set_text_content(Some(&mv.def().aim_hint()));
        }
    }

    /// A move landed the player on an anchor: if a move starts there, aim it.
    pub(crate) fn enter_anchor(&self, anchor: &MapObject) {
        if let Some(mv) = MOVES.iter().find(|mv| holds(anchor, mv.from)) {
            self.start_move((anchor.x, anchor.y), mv.id);
        }
    }

    /// Empty ground a move can be aimed from on foot.
    pub(crate) fn show_move_origin(&self, from: (f64, f64), mv: MoveId) {
        let button = Self::move_button(mv, mv.def().start, true);
        self.info.set_inner_html(&format!("<button type=\"button\" class=\"btn small close\" aria-label=\"Close\">×</button><h3>{} position</h3>{button}<span class=\"aim-hint\" role=\"status\"></span>", esc(mv.def().name)));
        self.info.set_hidden(false);
        self.panels().select(None, false);
        self.update_moves();
        if let Ok(Some(button)) = self.info.query_selector(".move[data-move]") {
            let me = self.me.clone();
            dom::listen(&button, "click", move |_| {
                if let Some(a) = me.upgrade() { a.start_move(from, mv); }
            });
        }
        if let Ok(Some(close)) = self.info.query_selector(".close") {
            let me = self.me.clone();
            dom::listen(&close, "click", move |_| {
                if let Some(a) = me.upgrade() { a.hide_info(); }
            });
        }
    }
}
