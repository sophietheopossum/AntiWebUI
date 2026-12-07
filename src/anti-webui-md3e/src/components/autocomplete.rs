//! Autocomplete fields: an outlined text field whose suggestions, which the app gives, open in a
//! list under it. The list has the sizes and colors of a menu. See
//! `docs/design/20-md3e-components.md`.

use super::menu::{Metrics, place_corners};
use super::surface::{Ink, elevation_shadows, focus_ring_inside, round, when};
use super::text_field::{MENU_HEIGHT, TextFieldStyle, outlined_text_field};
use crate::color::color_scheme;
use crate::motion::fast_effects;
use anti_webui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// What an autocomplete field suggests: the text it writes into the field when it is taken, and
/// the value the app knows it by.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion<T> {
    value: T,
    text: String,
    trailing: Option<String>,
    selected: bool,
}

/// A suggestion of `text`, which the app knows by `value`.
pub fn suggestion<T>(value: T, text: impl Into<String>) -> Suggestion<T> {
    Suggestion {
        value,
        text: text.into(),
        trailing: None,
        selected: false,
    }
}

impl<T> Suggestion<T> {
    /// A short text at the end of its row, such as how often it was used or what kind of thing it
    /// is, in the family of the field unless the style's `trailing_font_family` says another.
    pub fn trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// In the selected colors of a menu while `on` is true: for what the field holds already.
    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub fn value(&self) -> &T {
        &self.value
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

/// What Enter takes from the list of an autocomplete field while it is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EnterTakes {
    /// The suggestion the arrows have reached, and none before they have: until then Enter leaves
    /// what is typed as it is. For a field whose text is what counts, and which only suggests.
    #[default]
    Reached,
    /// The suggestion the arrows have reached, or else the first, which shows as reached while
    /// the arrows have not moved. For a field that is there to choose one of its suggestions.
    First,
}

/// The room between the rows of a list, and above and below them.
const ROW_GAP: f32 = 2.0;
/// The room on each side of the rows, and on the right of the rows of a list that scrolls, which
/// clears its thumb: the toolkit's, 6 wide and 2 in from the edge (anti-webui-core's paint.rs:29,
/// :1750-1751), with 2 more between it and the rows.
const ROW_SIDE: f32 = 4.0;
const ROW_SIDE_BY_THUMB: f32 = 10.0;

/// How high the list goes before it scrolls.
#[derive(Clone, Copy)]
enum Most {
    /// So many logical pixels.
    High(f32),
    /// So many rows, at the size the rows are.
    Rows(usize),
}

impl Most {
    fn height(self, m: Metrics) -> f32 {
        match self {
            Most::High(height) => height,
            Most::Rows(rows) => rows_height(m, rows),
        }
    }
}

/// How high a list of `rows` rows is.
fn rows_height(m: Metrics, rows: usize) -> f32 {
    rows as f32 * m.item_height + (rows + 1) as f32 * ROW_GAP
}

/// How an autocomplete field looks and what it does, besides what its field says.
pub struct AutocompleteStyle<T> {
    field: TextFieldStyle,
    most: Most,
    enter: EnterTakes,
    open_on_focus: bool,
    on_selected: bool,
    trailing_family: Option<FontFamily>,
    on_take: Option<OnTake<T>>,
    on_close: Option<Rc<dyn Fn()>>,
}

/// What is told the value of a suggestion that is taken.
type OnTake<T> = Rc<dyn Fn(&T)>;

impl<T> Default for AutocompleteStyle<T> {
    fn default() -> Self {
        Self {
            field: TextFieldStyle::new(),
            most: Most::High(MENU_HEIGHT),
            enter: EnterTakes::default(),
            open_on_focus: false,
            on_selected: false,
            trailing_family: None,
            on_take: None,
            on_close: None,
        }
    }
}

impl<T> AutocompleteStyle<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the field says and has around the text, as for [`outlined_text_field`]: its label,
    /// placeholder, family (which the list says its suggestions in too) and `input_ref`, say.
    /// What is typed reaches its `on_input`, and an Enter that takes no suggestion its
    /// `on_submit`.
    pub fn field(mut self, style: TextFieldStyle) -> Self {
        self.field = style;
        self
    }

    /// The most the list is high, in logical pixels, past which it scrolls: 280 unless set.
    pub fn max_height(mut self, height: f32) -> Self {
        self.most = Most::High(height);
        self
    }

    /// The most rows the list shows, past which it scrolls, at the size its rows are, compact or
    /// not: in place of a `max_height`.
    pub fn max_rows(mut self, rows: usize) -> Self {
        self.most = Most::Rows(rows);
        self
    }

    /// What Enter takes: [`EnterTakes::Reached`] unless set.
    pub fn enter_takes(mut self, rule: EnterTakes) -> Self {
        self.enter = rule;
        self
    }

    /// Opens the list also when the field gets the focus, and when it is pressed while the list
    /// is closed: for a field to choose from, whose suggestions are there before anything is
    /// typed.
    pub fn open_on_focus(mut self) -> Self {
        self.open_on_focus = true;
        self
    }

    /// While nothing is typed and the arrows have not moved, lights the first suggestion that is
    /// [`selected`](Suggestion::selected), in place of none or the first, and keeps it in view, as
    /// a dropdown's menu opens on what it holds: Enter then takes it again, whatever
    /// [`EnterTakes`] says, and Up and Down go on from it. Down opens a closed list on it too.
    /// Nothing is typed while nothing has been since the field got the focus or a suggestion was
    /// taken, whatever the field holds then, and while it holds no more than spaces. Once
    /// something is typed, or with nothing selected, it is as without this.
    pub fn open_on_selected(mut self) -> Self {
        self.on_selected = true;
        self
    }

    /// The family of the short texts at the ends of the rows, instead of the field's: monospace
    /// for counts beside names in Roboto Flex, say. Sizes stay those of the list.
    pub fn trailing_font_family(mut self, family: impl Into<FontFamily>) -> Self {
        self.trailing_family = Some(family.into());
        self
    }

    /// Called with the value of a suggestion when it is taken, once its text is in the field.
    pub fn on_take(mut self, f: impl Fn(&T) + 'static) -> Self {
        self.on_take = Some(Rc::new(f));
        self
    }

    /// Called when the list, open, closes with nothing taken while the field keeps the focus: on
    /// a press outside of the list and of the field, on Escape, on an Enter that takes nothing,
    /// and when the platform closes it. Not on a take, nor when the field loses the focus, the
    /// list open or not (its `on_focus_change` hears that), nor while the list only hides, with
    /// nothing to suggest or the field disabled, nor on a press on the field, which leaves the
    /// list open. Once it is called nothing counts as typed, as after a take, for
    /// [`open_on_selected`](Self::open_on_selected): for a field that puts back what it held
    /// before the list opened, which Down then opens the list on again.
    pub fn on_close(mut self, f: impl Fn() + 'static) -> Self {
        self.on_close = Some(Rc::new(f));
        self
    }
}

/// An outlined text field bound to `value`, whose suggestions open in a list under it, as wide as
/// the field, which scrolls past the style's `max_height` or `max_rows`, and whose rows then keep
/// clear of its thumb. `suggestions` gives them in the order
/// they are listed, and is read again when what it reads changes: the list follows what is typed,
/// and suggestions that come later, from a query, show while it is open.
///
/// The list opens when something is typed and with Down, and shows while the field has the focus
/// and there is something to suggest. Up and Down move a highlight through it, which is kept in
/// view and is gone again when the suggestions change. The pointer over a row lights it as a hover
/// does, and never moves the highlight. Enter takes the suggestion the highlight is on, as
/// [`EnterTakes`] has it; otherwise it closes the list and leaves what is typed as it is. Escape
/// closes the list and keeps the text, and goes on to what is around the field only while the
/// list is closed. A click takes a suggestion. Taking one writes its text into the field, with
/// the caret after it, and closes the list. The list closes when the field loses the focus, and
/// when the pointer is pressed outside of the list and of the field: that press does nothing
/// else in the window, as one outside of a menu, and the field keeps the keyboard. The pointer's
/// hover and wheel still reach the rest of the window while the list is open.
///
/// The field is 280 wide, as a text field is; `.w(..)` on what comes back makes it another width,
/// and the list with it. The rows are as high as a menu's, compact ones too, as the field is.
pub fn autocomplete_field<T: PartialEq + 'static>(
    value: Signal<String>,
    suggestions: impl Fn() -> Vec<Suggestion<T>> + 'static,
    style: AutocompleteStyle<T>,
) -> Div {
    let AutocompleteStyle {
        mut field,
        most,
        enter,
        open_on_focus,
        on_selected,
        trailing_family,
        on_take,
        on_close,
    } = style;
    let m = Metrics::now();
    let max_height = most.height(m);
    let input = *field.input_ref.get_or_insert_with(node_ref);
    // Of the suggestions and of what is at the ends of their rows.
    let families = (
        field.family.clone(),
        trailing_family.or_else(|| field.family.clone()),
    );
    let off = when(field.disabled.clone());
    let items = memo(move || Rc::new(suggestions()));
    let focused = signal(false);
    // The list is asked for: by typing, by Down, or by the focus with `open_on_focus`.
    let asked = signal(false);
    // The suggestion the arrows are on.
    let reached = signal(None::<usize>);
    // The arrows have moved since the list was asked for and the suggestions came.
    let moved = signal(false);
    // Something was typed since the field got the focus or a suggestion was taken.
    let typed = signal(false);
    // Other suggestions are not what the arrows went through.
    let started = Cell::new(false);
    effect(move || {
        items.with(|_| ());
        if started.replace(true) {
            reached.set(None);
            moved.set(false);
        }
    });
    // What the list opens on with `open_on_selected`: the first selected suggestion, while
    // nothing is typed: nothing since the focus or the last take, or no more than spaces.
    let selected = move || {
        if !on_selected || (typed.get() && value.with(|t| !t.trim().is_empty())) {
            return None;
        }
        items.with(|s| s.iter().position(|s| s.selected))
    };
    let lit = move || {
        let count = items.with(|s| s.len());
        if let Some(at) = reached.get().filter(|&at| at < count) {
            return Some(at);
        }
        if on_selected
            && !moved.get()
            && let Some(at) = selected()
        {
            return Some(at);
        }
        (enter == EnterTakes::First && count > 0).then_some(0)
    };
    let shown = {
        let off = off.clone();
        memo(move || focused.get() && asked.get() && !off() && items.with(|s| !s.is_empty()))
    };
    let close = move || {
        asked.set(false);
        reached.set(None);
        moved.set(false);
    };
    // The list, open, closes with nothing taken, and the field keeps the focus.
    let dropped: Rc<dyn Fn()> = Rc::new(move || {
        close();
        if let Some(f) = &on_close {
            typed.set(false);
            f();
        }
    });
    let take: Rc<dyn Fn(usize)> = Rc::new(move |at| {
        let list = untrack(|| items.get());
        let Some(chosen) = list.get(at) else {
            return;
        };
        let text = chosen.text.clone();
        input.set_text(&text, (text.len(), text.len()));
        value.set(text);
        close();
        typed.set(false);
        if let Some(f) = &on_take {
            f(&chosen.value);
        }
    });
    let keys = {
        let (take, dropped) = (take.clone(), dropped.clone());
        move |e: &KeyboardEvent| {
            let k = e.modifiers;
            if k.shift || k.ctrl || k.alt || k.logo {
                return;
            }
            let Key::Named(key) = &e.key else {
                return;
            };
            let open = untrack(|| shown.get());
            match key {
                NamedKey::ArrowDown => {
                    let count = untrack(|| items.with(|s| s.len()));
                    if count == 0 || off() {
                        return;
                    }
                    e.prevent_default();
                    if open {
                        let next = untrack(lit).map_or(0, |at| (at + 1).min(count - 1));
                        moved.set(true);
                        reached.set(Some(next));
                    } else {
                        asked.set(true);
                        // It opens on what is selected as it does by itself, if it opens so.
                        if untrack(selected).is_none() {
                            moved.set(true);
                            reached.set(Some(0));
                        }
                    }
                }
                NamedKey::ArrowUp if open => {
                    e.prevent_default();
                    // Up from the first goes back to what is typed, unless Enter takes the first
                    // anyway.
                    let next = untrack(lit).and_then(|at| at.checked_sub(1));
                    moved.set(true);
                    reached.set(next);
                }
                NamedKey::Enter => match untrack(lit).filter(|_| open) {
                    Some(at) => {
                        e.prevent_default();
                        take(at);
                    }
                    None if open => dropped(),
                    None => close(),
                },
                NamedKey::Escape if open => {
                    e.prevent_default();
                    e.stop_propagation();
                    dropped();
                }
                _ => {}
            }
        }
    };
    let field = field
        .on_focus_change(move |on| {
            focused.set(on);
            typed.set(false);
            if !on {
                close();
            } else if open_on_focus {
                asked.set(true);
            }
        })
        .on_input(move |_| {
            asked.set(true);
            typed.set(true);
            reached.set(None);
            moved.set(false);
        });

    let width = signal(0.0f32);
    let anchor = node_ref();
    let list = show(
        move || shown.get(),
        move || {
            let fade = animated(0.0f32);
            untrack(|| fade.spring_to(1.0, fast_effects()));
            let (families, take, dropped) = (families.clone(), take.clone(), dropped.clone());
            // Built again when the suggestions change, so that it shows them from the top.
            let rows = dyn_view(move || {
                let list = items.get();
                let total = list.len();
                let scrolls = rows_height(m, total) > max_height;
                div()
                    .flex()
                    .flex_col()
                    .gap(ROW_GAP)
                    .py(ROW_GAP)
                    .max_h(max_height)
                    .min_h(0.0)
                    .overflow_y_scroll()
                    .rounded(m.group_corners.0)
                    .shadows(elevation_shadows(2.0))
                    .dyn_style(move |s| {
                        let s = s
                            .bg(color_scheme().surface_container_low)
                            .opacity(fade.get().clamp(0.0, 1.0));
                        match width.get() {
                            w if w > 0.0 => s.w(w),
                            _ => s,
                        }
                    })
                    .children(
                        list.iter()
                            .enumerate()
                            .map(|(at, s)| {
                                row(m, s, (at, total), scrolls, lit, &families, take.clone())
                            })
                            .collect::<Vec<_>>(),
                    )
            });
            // A bubble, which leaves the keyboard with the field, and which a press outside of it
            // and of the field closes as one closes a menu.
            popup()
                .kind(PopupKind::Bubble)
                .placement(Placement::BelowStart)
                .gap(4)
                .anchor(anchor)
                .match_anchor_width()
                .closes_on_press_outside()
                .on_dismiss(move || dropped())
                .child(rows)
        },
    );
    outlined_text_field(value, field)
        .node_ref(anchor)
        .on_resized(move |w, _| width.set(w))
        .on_key_down(keys)
        .on_pointer_down(move |e| {
            if open_on_focus && e.button == Some(PointerButton::Primary) && focused.get_untracked()
            {
                asked.set(true);
            }
        })
        .child(list)
}

/// The row of suggestion `s`, number `at` of `total`, which the keys light while `lit` says so,
/// in a list that `scrolls` or not.
fn row<T>(
    m: Metrics,
    s: &Suggestion<T>,
    (at, total): (usize, usize),
    scrolls: bool,
    lit: impl Fn() -> Option<usize> + 'static,
    families: &(Option<FontFamily>, Option<FontFamily>),
    take: Rc<dyn Fn(usize)>,
) -> Div {
    let selected = s.selected;
    let node = node_ref();
    let ink = Ink::new(
        move |c| {
            if selected {
                c.on_tertiary_container
            } else {
                c.on_surface
            }
        },
        || false,
    );
    // The field has the focus; the row the keys are on shows it, and is brought into view, also
    // when the list is built with it lit, once the row is in the window.
    let focused = ink.focused;
    effect(move || {
        let on = lit() == Some(at);
        focused.set(on);
        if on && node.get().is_some() {
            node.scroll_into_view();
        }
    });
    let (outer, inner) = m.item_corners;
    let [a, b, c, d] = if selected {
        round(outer)
    } else {
        place_corners(at, total, outer, inner)
    };
    let label = m.label.apply_family(
        div()
            .flex_grow(1.0f32)
            .flex_basis(0.0)
            .min_w(0.0)
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text(s.text.clone())),
        &families.0,
    );
    let trailing = s.trailing.clone().map(|line| {
        m.label
            .apply_family(
                div()
                    .flex_none()
                    .ml(12.0)
                    .whitespace_nowrap()
                    .child(text(line)),
                &families.1,
            )
            .dyn_style(move |st| {
                let k = color_scheme();
                st.text_color(if selected {
                    k.on_tertiary_container
                } else {
                    k.on_surface_variant
                })
            })
    });
    let mut node_box = div()
        .flex()
        .flex_row()
        .items_center()
        .ml(ROW_SIDE)
        .mr(if scrolls { ROW_SIDE_BY_THUMB } else { ROW_SIDE })
        .min_h(m.item_height)
        .px(m.item_pad)
        .select_none()
        .cursor(CursorIcon::Pointer)
        .node_ref(node)
        .dyn_style(move |st| {
            let k = color_scheme();
            let st = if selected {
                st.bg(k.tertiary_container)
                    .text_color(k.on_tertiary_container)
            } else {
                st.bg(k.surface_container_low).text_color(k.on_surface)
            };
            focus_ring_inside(st, focused.get(), &k)
        })
        .on_click(move |_| take(at))
        .child(label)
        .children(trailing);
    let style = node_box.style_mut();
    style.radius_top_left = Some(a);
    style.radius_top_right = Some(b);
    style.radius_bottom_right = Some(c);
    style.radius_bottom_left = Some(d);
    ink.paint(ink.listen(node_box))
}
