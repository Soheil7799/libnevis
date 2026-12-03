//! The right-click menu's look and keys, shared by the note (`editor/spelling.rs`) and the text
//! input (`input.rs`): a list of rows in groups, a line between two groups, the row the keyboard
//! is on tinted. It opens over everything (`deferred`), takes the pointer for itself
//! (`occlude`: what lies under it is neither hovered nor clicked) and closes on a click outside.
//! Keyboard focus stays on the text; its owner binds ↑ ↓ Enter Esc while it shows.

use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, Div, MouseDownEvent, Pixels, Point, SharedString, Stateful, Window, anchored,
    deferred, div, prelude::*, px,
};

use crate::theme::{Style, hsla};

/// One row of a menu.
pub(crate) struct Row {
    pub label: SharedString,
    /// Rows of one group are listed together, a line between groups.
    pub group: u8,
    /// Greyed out and not picked when false.
    pub enabled: bool,
    /// A radio row (a language), and whether it is the one on.
    pub toggled: Option<bool>,
}

impl Row {
    pub fn new(label: impl Into<SharedString>, group: u8, enabled: bool) -> Self {
        Row { label: label.into(), group, enabled, toggled: None }
    }
}

/// The row after (`down`) or before `chosen` that can be picked, round the ends; `chosen`
/// itself when none other can.
pub(crate) fn step(enabled: &[bool], chosen: usize, down: bool) -> usize {
    let n = enabled.len();
    (1..=n)
        .map(|k| if down { (chosen + k) % n } else { (chosen + n * k - k) % n })
        .find(|&ix| enabled[ix])
        .unwrap_or(chosen)
}

/// The first row that can be picked (where the keyboard starts), 0 when none can.
pub(crate) fn first(enabled: &[bool]) -> usize {
    enabled.iter().position(|&e| e).unwrap_or(0)
}

/// The menu `name`d for a screen reader, its `notes` (quiet lines, "No corrections") above the
/// rows. `pick` runs with an enabled row's index when it is clicked; `close` on a click outside.
#[expect(clippy::too_many_arguments, reason = "each is one part of the menu; a struct would only rename them")]
pub(crate) fn list(
    id: &'static str,
    name: &'static str,
    style: &Style,
    notes: &[&'static str],
    rows: &[Row],
    chosen: usize,
    pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let c = &style.colors;
    let pick = Rc::new(pick);
    let mut list = div()
        .id(id)
        .role(gpui::Role::Menu)
        .aria_label(name)
        .occlude()
        .flex()
        .flex_col()
        .min_w(px(200.))
        .p_1()
        .bg(hsla(c.surface))
        .border_1()
        .border_color(hsla(c.border))
        .rounded_md()
        .shadow_md()
        .text_size(px(14.))
        .font_family(style.body.clone())
        .on_mouse_down_out(close);
    for note in notes {
        list = list.child(div().px_3().py_1().text_color(hsla(c.dim)).child(*note));
    }
    for (ix, row) in rows.iter().enumerate() {
        if ix > 0 && rows[ix - 1].group != row.group {
            list = list.child(div().my_1().h(px(1.)).bg(hsla(c.border)));
        }
        let on = ix == chosen && row.enabled;
        // shortcut: GPUI's div has no "disabled" accessibility state; the name says it until it does.
        let spoken: SharedString =
            if row.enabled { row.label.clone() } else { format!("{}, unavailable", row.label).into() };
        let item = div()
            .id((id, ix))
            .px_3()
            .py_1()
            .rounded_sm()
            .aria_label(spoken)
            .aria_selected(on)
            // shortcut: the keyboard's row is not announced as it moves (focus stays on the
            // text, and GPUI drops `aria_active_descendant` under `deferred`); give the menu its
            // own focus handle when a screen reader user needs it.
            .when(on, |s| s.bg(hsla(c.selection)))
            .when_some(row.toggled, |s, toggled| {
                let state = if toggled { gpui::Toggled::True } else { gpui::Toggled::False };
                s.role(gpui::Role::MenuItemRadio).aria_toggled(state).when(toggled, |s| s.font_weight(gpui::FontWeight::BOLD))
            })
            .when(row.toggled.is_none(), |s| s.role(gpui::Role::MenuItem))
            .when(row.enabled, |s| {
                let pick = pick.clone();
                s.cursor_pointer()
                    .text_color(hsla(c.text))
                    .hover(|s| s.bg(hsla(c.selection)))
                    .on_click(move |_, window, cx| pick(&ix, window, cx))
            })
            .when(!row.enabled, |s| s.text_color(hsla(c.dim)))
            .child(row.label.clone());
        list = list.child(item);
    }
    list
}

/// `list` over everything at `at`, kept inside the window. In right-to-left text it opens
/// towards the left, its top-right corner at `at`.
pub(crate) fn popup(at: Point<Pixels>, rtl: bool, list: Stateful<Div>) -> AnyElement {
    let corner = if rtl { Anchor::TopRight } else { Anchor::TopLeft };
    deferred(anchored().anchor(corner).position(at).snap_to_window().child(list)).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_skips_rows_that_cannot_run() {
        let enabled = [false, true, false, true];
        assert_eq!(first(&enabled), 1);
        assert_eq!(step(&enabled, 1, true), 3);
        assert_eq!(step(&enabled, 3, true), 1);
        assert_eq!(step(&enabled, 1, false), 3);
        assert_eq!(step(&[false, false], 0, true), 0);
        assert_eq!(first(&[false]), 0);
    }
}
