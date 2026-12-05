//! A line of text too long for its box that ends in "…" (`text_ellipsis`, CSS `text-overflow`).
//! See `docs/design/04-text.md`. Each test runs on its own thread, so the thread-local document
//! starts empty.

use anti_webui_core::Ui;
use anti_webui_core::event::{Key, KeyEvent, Modifiers, NamedKey, WindowEvent};
use anti_webui_core::geometry::{RectI, Scale, SizeI};
use anti_webui_core::prelude::*;
use anti_webui_core::scene::{Glyph, GlyphRun, Primitive};
use anti_webui_core::text::selection::{select_all, selected_text};
use anti_webui_core::text::shape_glyphs;
use anti_webui_core::tree::{NodeKind, with_doc};
use std::time::Instant;

/// 67 characters, far wider than 120 pixels at the default 14.
const LONG: &str = "A line of text that is far too long for the narrow box it is put in";

fn mount<V: IntoView>(f: impl FnOnce() -> V) -> Ui {
    let mut ui = Ui::new(f);
    ui.handle_event(WindowEvent::Resized {
        size: SizeI::new(600, 200),
        scale: Scale::ONE,
    });
    ui.handle_event(WindowEvent::Focused(true));
    ui.update();
    ui
}

/// The glyph runs painted now, in the order they are painted.
fn painted(ui: &mut Ui) -> Vec<GlyphRun> {
    ui.update();
    let scene = ui.paint(Instant::now());
    let runs: Vec<GlyphRun> = scene
        .primitives
        .iter()
        .filter_map(|p| match p {
            Primitive::Glyphs(g) => Some(g.clone()),
            _ => None,
        })
        .collect();
    assert!(!runs.is_empty(), "something is painted");
    runs
}

/// "…" in the default style: its glyph and how wide it is.
fn mark() -> (u32, f32) {
    let shaped = shape_glyphs("…", &Style::default());
    (shaped.runs[0].glyphs[0].id, shaped.width)
}

fn is_mark(run: &GlyphRun) -> bool {
    run.glyphs.len() == 1 && run.glyphs[0].id == mark().0
}

fn has_mark(runs: &[GlyphRun]) -> bool {
    let id = mark().0;
    runs.iter().any(|r| r.glyphs.iter().any(|g| g.id == id))
}

/// The glyphs before the last run, which is the mark.
fn kept(runs: &[GlyphRun]) -> Vec<Glyph> {
    runs[..runs.len() - 1]
        .iter()
        .flat_map(|r| r.glyphs.iter().copied())
        .collect()
}

/// Where the text node that says `s` is.
fn text_rect(s: &str) -> RectI {
    with_doc(|d| {
        let id = d
            .nodes
            .iter()
            .find_map(|(id, n)| matches!(&n.kind, NodeKind::Text(t) if t.text == s).then_some(id))
            .expect("the text");
        d.window_rect(id).expect("laid out")
    })
}

fn key(ui: &mut Ui, named: NamedKey) {
    for pressed in [true, false] {
        ui.handle_event(WindowEvent::Key(KeyEvent {
            key: Key::Named(named),
            text: None,
            modifiers: Modifiers::default(),
            pressed,
            repeat: false,
        }));
    }
    ui.update();
}

#[test]
fn a_line_too_long_for_its_box_ends_in_an_ellipsis_inside_it() {
    let mut ui = mount(|| {
        div()
            .w(120.0)
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text(LONG))
    });
    let runs = painted(&mut ui);
    assert!(
        is_mark(runs.last().unwrap()),
        "the last run is the mark alone"
    );
    let at = runs.last().unwrap().glyphs[0].x;
    let (_, width) = mark();
    assert!(at + width <= 120.0, "inside the box: {at} + {width}");
    let kept = kept(&runs);
    assert!(!kept.is_empty());
    assert!(
        kept.iter().all(|g| g.x < at),
        "every letter kept is before it"
    );
    assert!(kept.len() < LONG.chars().count(), "{} kept", kept.len());
    assert_eq!(text_rect(LONG).width, 120);
}

#[test]
fn without_it_a_long_line_still_sticks_out() {
    let mut ui = mount(|| div().w(120.0).whitespace_nowrap().child(text(LONG)));
    let runs = painted(&mut ui);
    assert!(!has_mark(&runs));
    let last = runs.iter().flat_map(|r| r.glyphs.iter()).last().unwrap();
    assert!(last.x > 120.0, "painted past its box: {}", last.x);
    let mut ui = mount(|| {
        div()
            .w(120.0)
            .flex()
            .flex_row()
            .whitespace_nowrap()
            .child(text(LONG))
    });
    painted(&mut ui);
    assert!(text_rect(LONG).width > 120, "as wide as it is");
}

/// The glyphs of `s` in a box 400 wide, with or without the property.
fn glyphs_of(s: &'static str, ellipsis: bool) -> Vec<(u32, f32, f32)> {
    let mut ui = mount(move || {
        let d = div().w(400.0).whitespace_nowrap();
        let d = if ellipsis { d.text_ellipsis() } else { d };
        d.child(text(s))
    });
    painted(&mut ui)
        .iter()
        .flat_map(|r| r.glyphs.iter().map(|g| (g.id, g.x, g.y)))
        .collect()
}

#[test]
fn text_that_fits_draws_the_same_glyphs_with_and_without_it() {
    let short = "Fits";
    assert_eq!(glyphs_of(short, true), glyphs_of(short, false));
}

#[test]
fn a_flex_item_that_ends_in_an_ellipsis_shrinks_to_its_room() {
    let mut ui = mount(|| {
        div()
            .w(120.0)
            .flex()
            .flex_row()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text(LONG))
    });
    let runs = painted(&mut ui);
    assert!(text_rect(LONG).width <= 120, "{:?}", text_rect(LONG));
    assert!(is_mark(runs.last().unwrap()));
}

#[test]
fn each_line_of_a_text_with_hard_breaks_is_cut_on_its_own() {
    let both = format!("short\n{LONG}");
    let shown = both.clone();
    let mut ui = mount(move || {
        div()
            .w(120.0)
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text(shown))
    });
    let runs = painted(&mut ui);
    let first_y = runs[0].glyphs[0].y;
    let first: Vec<u32> = runs
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .filter(|g| g.y == first_y)
        .map(|g| g.id)
        .collect();
    let mark = runs.last().unwrap();
    assert!(is_mark(mark));
    assert!(mark.glyphs[0].y > first_y, "on the second line");
    assert_eq!(
        runs.iter().filter(|r| is_mark(r)).count(),
        1,
        "the first line fits"
    );
    drop(ui);
    // The first line as it is drawn with nothing cut.
    let mut ui = mount(|| {
        div()
            .w(120.0)
            .whitespace_nowrap()
            .child(text("short\nshort"))
    });
    let whole = painted(&mut ui);
    let y = whole[0].glyphs[0].y;
    let expected: Vec<u32> = whole
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .filter(|g| g.y == y)
        .map(|g| g.id)
        .collect();
    assert_eq!(first, expected);
}

#[test]
fn the_whole_text_stays_for_selection_and_access() {
    let mut ui = mount(|| {
        div()
            .w(120.0)
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text(LONG))
    });
    painted(&mut ui);
    assert!(accessibility::snapshot().find(Role::Text, LONG).is_some());
    let all = with_doc(|d| select_all(d).map(|s| selected_text(d, &s)));
    assert_eq!(all.as_deref(), Some(LONG));
}

#[test]
fn a_read_only_input_too_long_for_its_box_ends_in_an_ellipsis() {
    let value = signal(LONG.to_string());
    let field = node_ref();
    let mut ui = mount(move || {
        div().child(
            text_input()
                .value(value)
                .read_only(true)
                .w(120.0)
                .text_ellipsis()
                .node_ref(field),
        )
    });
    let runs = painted(&mut ui);
    assert!(
        is_mark(runs.last().unwrap()),
        "the last run is the mark alone"
    );
    let at = runs.last().unwrap().glyphs[0].x;
    let (_, width) = mark();
    let r = field.rect().unwrap();
    assert!(
        at + width <= r.right() as f32,
        "inside it: {at} + {width}, {r:?}"
    );
    assert!(kept(&runs).iter().all(|g| g.x < at));
    field.focus();
    assert!(
        is_mark(painted(&mut ui).last().unwrap()),
        "focused, a read-only input shows no caret and keeps the mark"
    );
}

/// A read-only input with `LONG` in it that ends in "…", and something after it to take the
/// focus, as a dropdown field and the next control are.
fn read_only_then_other() -> (Ui, NodeRef, Signal<String>) {
    let value = signal(LONG.to_string());
    let field = node_ref();
    let ui = mount(move || {
        div()
            .child(
                text_input()
                    .value(value)
                    .read_only(true)
                    .w(120.0)
                    .text_ellipsis()
                    .node_ref(field),
            )
            .child(div().w(10.0).h(10.0).focusable())
    });
    (ui, field, value)
}

fn scroll_x(field: NodeRef) -> i32 {
    with_doc(|d| {
        d.get(field.get().unwrap())
            .unwrap()
            .edit()
            .unwrap()
            .scroll
            .x
    })
}

fn tab(ui: &mut Ui) {
    for pressed in [true, false] {
        ui.handle_event(WindowEvent::Key(KeyEvent {
            key: Key::Named(NamedKey::Tab),
            text: None,
            modifiers: Modifiers::default(),
            pressed,
            repeat: false,
        }));
    }
}

#[test]
fn tab_scrolls_a_read_only_input_to_its_end_and_out_of_it_back_to_its_start() {
    let (mut ui, field, _) = read_only_then_other();
    let at_rest = painted(&mut ui);
    assert!(is_mark(at_rest.last().unwrap()));
    // Tab selects all of it, which puts the caret at its end and scrolls there.
    key(&mut ui, NamedKey::Tab);
    assert!(scroll_x(field) > 0, "scrolled to its end");
    assert!(!has_mark(&painted(&mut ui)));
    // Out of it: its start again, and the mark.
    key(&mut ui, NamedKey::Tab);
    assert_eq!(scroll_x(field), 0);
    let runs = painted(&mut ui);
    assert!(is_mark(runs.last().unwrap()));
    assert_eq!(
        all_glyphs(&runs),
        all_glyphs(&at_rest),
        "as before the focus came"
    );
}

#[test]
fn tab_in_and_out_with_no_update_between_leaves_a_read_only_input_at_its_start() {
    let (mut ui, field, _) = read_only_then_other();
    let at_rest = painted(&mut ui);
    tab(&mut ui);
    tab(&mut ui);
    let runs = painted(&mut ui);
    assert_eq!(scroll_x(field), 0);
    assert!(is_mark(runs.last().unwrap()));
    assert_eq!(all_glyphs(&runs), all_glyphs(&at_rest));
}

#[test]
fn a_long_value_set_while_a_read_only_input_has_no_focus_shows_its_start() {
    let (mut ui, field, value) = read_only_then_other();
    let at_rest = painted(&mut ui);
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::Tab);
    painted(&mut ui);
    // Its caret is still at the end of the old value, which is within the new one.
    value.set(format!("{LONG}, and then a few more words"));
    let runs = painted(&mut ui);
    assert_eq!(scroll_x(field), 0);
    assert!(is_mark(runs.last().unwrap()));
    assert_eq!(kept(&runs), kept(&at_rest), "the same start");
}

#[test]
fn an_input_that_does_not_end_in_an_ellipsis_keeps_its_scroll_when_it_loses_the_focus() {
    let (mut ui, field, other) = editable(false);
    field.focus();
    ui.update();
    key(&mut ui, NamedKey::End);
    let scrolled = scroll_x(field);
    assert!(scrolled > 0);
    other.focus();
    painted(&mut ui);
    assert_eq!(scroll_x(field), scrolled, "as before");
}

/// An input with `LONG` in it, editable, with something else to take the focus.
fn editable(ellipsis: bool) -> (Ui, NodeRef, NodeRef) {
    let value = signal(LONG.to_string());
    let (field, other) = (node_ref(), node_ref());
    let ui = mount(move || {
        let input = text_input().value(value).w(120.0).node_ref(field);
        let input = if ellipsis {
            input.text_ellipsis()
        } else {
            input
        };
        div()
            .child(input)
            .child(div().w(10.0).h(10.0).focusable().node_ref(other))
    });
    (ui, field, other)
}

fn all_glyphs(runs: &[GlyphRun]) -> Vec<(u32, f32, f32)> {
    runs.iter()
        .flat_map(|r| r.glyphs.iter().map(|g| (g.id, g.x, g.y)))
        .collect()
}

#[test]
fn an_input_with_its_caret_shows_its_text_as_before() {
    let (mut ui, field, _) = editable(false);
    field.focus();
    let without = all_glyphs(&painted(&mut ui));
    drop(ui);
    let (mut ui, field, other) = editable(true);
    field.focus();
    let runs_focused = painted(&mut ui);
    assert!(!has_mark(&runs_focused), "the caret shows where it is");
    assert_eq!(all_glyphs(&runs_focused), without);
    // The focus goes, and it ends in "…" again.
    other.focus();
    let after = painted(&mut ui);
    assert!(is_mark(after.last().unwrap()));
}

#[test]
fn an_input_scrolled_from_its_start_shows_no_ellipsis() {
    let value = signal(LONG.to_string());
    let field = node_ref();
    let mut ui = mount(move || {
        div().child(
            text_input()
                .value(value)
                .read_only(true)
                .w(120.0)
                .text_ellipsis()
                .node_ref(field),
        )
    });
    assert!(has_mark(&painted(&mut ui)));
    field.focus();
    ui.update();
    key(&mut ui, NamedKey::End);
    let scroll = with_doc(|d| {
        d.get(field.get().unwrap())
            .unwrap()
            .edit()
            .unwrap()
            .scroll
            .x
    });
    assert!(scroll > 0, "the End key scrolled it");
    assert!(!has_mark(&painted(&mut ui)));
}

#[test]
fn turning_it_on_lays_the_text_out_again() {
    let on = signal(false);
    let mut ui = mount(move || {
        div()
            .w(120.0)
            .flex()
            .flex_row()
            .whitespace_nowrap()
            .dyn_style(move |s| if on.get() { s.text_ellipsis() } else { s })
            .child(text(LONG))
    });
    assert!(!has_mark(&painted(&mut ui)));
    assert!(text_rect(LONG).width > 120);
    on.set(true);
    let runs = painted(&mut ui);
    assert!(text_rect(LONG).width <= 120, "{:?}", text_rect(LONG));
    assert!(is_mark(runs.last().unwrap()));
}

#[test]
fn a_shadow_is_cut_as_its_text_is() {
    let mut ui = mount(|| {
        div()
            .w(120.0)
            .whitespace_nowrap()
            .text_ellipsis()
            .text_shadow(TextShadow {
                offset_x: 2.0,
                offset_y: 2.0,
                blur: 0.0,
                color: Color::from_rgb(0xff0000),
            })
            .child(text(LONG))
    });
    let runs = painted(&mut ui);
    // The shadow's runs come first, then the letters'.
    let marks: Vec<usize> = (0..runs.len()).filter(|&i| is_mark(&runs[i])).collect();
    assert_eq!(marks.len(), 2, "one for the shadow and one for the letters");
    let shadow: usize = runs[..marks[0]].iter().map(|r| r.glyphs.len()).sum();
    let letters: usize = runs[marks[0] + 1..marks[1]]
        .iter()
        .map(|r| r.glyphs.len())
        .sum();
    assert_eq!(shadow, letters);
    let (a, b) = (runs[marks[0]].glyphs[0], runs[marks[1]].glyphs[0]);
    assert_eq!(a.x - b.x, 2.0, "the shadow's mark is where the shadow is");
}

#[test]
fn an_estimate_of_text_that_ends_in_an_ellipsis_is_no_wider_than_its_room() {
    // Far below what shows, the block is skipped and takes the size it is estimated to have
    // (`docs/design/29-content-visibility.md`): as a flex item it shrinks to the row, as the
    // text in it does once it is laid out.
    let block = node_ref();
    let _ui = mount(move || {
        div()
            .w(400.0)
            .h(200.0)
            .overflow_y_scroll()
            .child(div().h(3000.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .w(120.0)
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(
                        div()
                            .content_visibility_auto()
                            .estimate_contents()
                            .node_ref(block)
                            .child(text(LONG)),
                    ),
            )
    });
    let skipped = with_doc(|d| {
        d.nodes
            .values()
            .any(|n| matches!(&n.kind, NodeKind::Text(t) if t.text == LONG) && !n.visible)
    });
    assert!(skipped, "the text in it is not laid out");
    let r = block.rect().unwrap();
    assert!(r.width <= 120, "{r:?}");
}
