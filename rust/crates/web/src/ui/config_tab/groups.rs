//! The Settings / Graphics tab's behaviour: the header's parts, undo and import, the search filter,
//! and building and syncing the groups.

use crate::ui::setting_rows::{matches, search_words};
use crate::ui::tab::TabCtx;
use crate::dom::{append, clear_timeout, h, listen, replace_children, set_hidden, set_text, set_timeout, toggle_class};
use jsnum::to_js_string;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlButtonElement, HtmlTextAreaElement};
use super::{ConfigTab, Group};

impl ConfigTab {
    // the header's parts by position (kept in the DOM only, as the TS keeps them in closures)
    pub(super) fn bar_kid(&self, i: u32) -> Element {
        self.head.children().item(i).unwrap()
    }
    pub(super) fn status(&self) -> Element {
        self.bar_kid(3)
    }
    pub(super) fn fallback_box(&self) -> Element {
        self.bar_kid(4)
    }
    pub(super) fn import_box(&self) -> Element {
        self.bar_kid(5)
    }
    pub(super) fn import_ta(&self) -> HtmlTextAreaElement {
        self.import_box().children().item(1).unwrap().unchecked_into()
    }
    pub(super) fn import_err(&self) -> Element {
        self.import_box().children().item(3).unwrap()
    }
    pub(super) fn import_btn(&self) -> HtmlButtonElement {
        self.bar_kid(0).children().item(5).unwrap().unchecked_into()
    }

    pub(super) fn undo(&self) {
        let Some(f) = self.undo_fn.borrow_mut().take() else { return };
        clear_timeout(self.undo_timer.get());
        f();
        replace_children(&self.undo_box, vec!["Restored.".into()]);
        let ub = self.undo_box.clone();
        self.undo_timer.set(set_timeout(2500.0, move || replace_children(&ub, vec![])));
        let _ = self.reset_btn.focus();
    }

    pub(super) fn do_import(&self, status: &Element, ta: &HtmlTextAreaElement, ib: &Element, ibtn: &HtmlButtonElement, ie: &Element, fb: &Element) {
        match self.o.import_json(&ta.value()) {
            Ok(msg) => {
                set_text(status, &msg);
                ta.set_value("");
                toggle_import(ib, ibtn, ie, fb, ta, false);
                let _ = ibtn.focus();
            }
            Err(e) => {
                set_text(ie, &e);
                set_hidden(ie, false);
            }
        }
    }

    pub(super) fn set_query(&self, q: &str, write_back: bool) {
        *self.query.borrow_mut() = q.to_string();
        if write_back {
            self.search.set_value(q);
            let _ = self.search.focus();
        }
        self.filter();
    }

    pub(super) fn filter(&self) {
        let query = self.query.borrow().clone();
        let words = search_words(&query);
        set_hidden(&self.clear_btn, query.is_empty());
        let mut any = 0.0;
        let groups = self.groups.borrow().clone();
        for g in &groups {
            let mut n = 0.0;
            for r in &g.rows {
                let ok = words.is_empty() || matches(&r.text, &words);
                r.el.set_hidden(!ok);
                (r.highlight)(if ok { &words } else { &[] });
                if ok {
                    n += 1.0;
                }
            }
            let show = if g.search_only { !words.is_empty() && n > 0.0 } else { n > 0.0 };
            set_hidden(&g.sec, !show);
            let open = !words.is_empty() || !self.collapsed.borrow().contains(&g.name);
            set_hidden(&g.body, !open);
            g.head.set_attribute("aria-expanded", if open { "true" } else { "false" }).unwrap();
            if show {
                any += n;
            }
        }
        let ctx = self.ctx.borrow().clone();
        let other = if words.is_empty() { 0.0 } else { self.o.other_count(&words, ctx.as_ref()) };
        set_hidden(&self.other_box, other == 0.0);
        set_text(&self.other_btn, &format!("{} more in {} →", to_js_string(other), self.o.other_label()));
        set_text(&self.empty_q, &format!("“{}”", js_trim(&query)));
        set_hidden(&self.empty, any > 0.0 || words.is_empty());
    }

    pub(super) fn mk(&self, name: &str, search_only: bool) -> Rc<Group> {
        let badge = h("span").a("class", "pa-grp-n pa-num").el();
        let gh = h("button")
            .a("class", "pa-grp-h")
            .a("type", "button")
            .a("aria-expanded", "true")
            .k(h("span").a("class", "pa-grp-tw").a("aria-hidden", "true"))
            .k(h("span").a("class", "pa-grp-t").k(strip_graphics(name)))
            .k(&badge)
            .el();
        let body = h("div").a("class", "pa-grp-b").el();
        let sec = h("section").a("class", "pa-grp").a("data-group", name).k(&gh).k(&body).el();
        let w = self.me.borrow().clone();
        let nm = name.to_string();
        listen(&gh, "click", move |_| {
            let Some(t) = w.upgrade() else { return };
            if !t.query.borrow().is_empty() {
                return;
            }
            {
                let mut c = t.collapsed.borrow_mut();
                if let Some(i) = c.iter().position(|x| *x == nm) {
                    c.remove(i);
                } else {
                    c.push(nm.clone());
                }
            }
            t.filter();
        });
        append(&self.groups_box, &sec);
        Rc::new(Group { name: name.into(), sec, head: gh, body, badge, rows: Vec::new(), search_only })
    }

    pub(super) fn build(&self, c: Option<&TabCtx>) {
        for (name, search_only, rows) in self.o.build(c) {
            let mut g = self.mk(&name, search_only);
            let gm = Rc::get_mut(&mut g).unwrap();
            gm.rows = rows.into_iter().map(Rc::new).collect();
            self.groups.borrow_mut().push(g);
        }
        for g in self.groups.borrow().iter() {
            for r in &g.rows {
                self.rows.borrow_mut().push(r.clone());
                append(&g.body, &r.el);
            }
        }
        append(&self.el, h("p").a("class", "pa-note pa-intro").k(self.o.intro()));
        append(&self.el, &self.empty);
        append(&self.el, &self.groups_box);
        self.built.set(true);
        self.filter();
    }

    pub(super) fn sync(&self) {
        if !self.built.get() {
            return;
        }
        let ctx = self.ctx.borrow().clone();
        let rows = self.rows.borrow().clone();
        for r in &rows {
            (r.sync)(ctx.as_ref().map(|c| &*c.world), ctx.as_ref().map(|c| &*c.ix));
        }
        for g in self.groups.borrow().iter() {
            let n: f64 = g.rows.iter().fold(0.0, |a, r| a + (r.changed)());
            set_text(&g.badge, &if n != 0.0 { format!("{} changed", to_js_string(n)) } else { String::new() });
            set_hidden(&g.badge, n == 0.0);
        }
        let n = self.o.changes();
        set_text(&self.count, &if n != 0.0 { format!("{} changed", to_js_string(n)) } else { "All defaults".into() });
        toggle_class(&self.count, "is-mod", n > 0.0);
        self.reset_btn.set_disabled(n == 0.0);
        if !self.query.borrow().is_empty() {
            self.filter();
        }
    }

    /// focus the search box, optionally replacing its text
    pub fn focus_search(&self, q: Option<&str>) {
        if let Some(q) = q {
            self.search.set_value(q);
            *self.query.borrow_mut() = q.into();
            self.filter();
        }
        let _ = self.search.focus();
        if q.is_none() {
            self.search.select();
        }
    }

    /// `render(c)` with a possibly missing ctx
    pub fn render_opt(&self, c: Option<&TabCtx>) {
        *self.ctx.borrow_mut() = c.cloned();
        if !self.built.get() && (c.is_some() || !self.o.needs_world()) {
            self.build(c);
        }
        self.sync();
    }
}


pub(super) fn toggle_import(ib: &Element, ibtn: &Element, ie: &Element, fb: &Element, ta: &HtmlTextAreaElement, open: bool) {
    set_hidden(ib, !open);
    ibtn.set_attribute("aria-expanded", if open { "true" } else { "false" }).unwrap();
    set_hidden(ie, true);
    if open {
        set_hidden(fb, true);
        let _ = ta.focus();
    }
}

/// `name.replace(/^Graphics:\s*/i, '')`
pub(super) fn strip_graphics(name: &str) -> String {
    if name.len() >= 9 && name[..9].eq_ignore_ascii_case("graphics:") {
        return name[9..].trim_start().to_string();
    }
    name.to_string()
}

/// JS `String.prototype.trim`
pub fn js_trim(s: &str) -> String {
    String::from(js_sys::JsString::from(s).trim())
}
