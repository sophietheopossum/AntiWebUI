//! Transforms: what gets painted again, what moves, and what the pointer finds.

use anti_webui_core::Ui;
use anti_webui_core::damage;
use anti_webui_core::event::*;
use anti_webui_core::geometry::{PointF, RectI, Scale, SizeI};
use anti_webui_core::prelude::*;
use anti_webui_core::scene::{Layer, Primitive, Scene};
use anti_webui_core::text::selection;
use anti_webui_core::tree::{NodeKind, with_doc};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

fn window(ui: &mut Ui, w: i32, h: i32) {
    window_at(ui, w, h, Scale::ONE);
}

fn window_at(ui: &mut Ui, w: i32, h: i32, scale: Scale) {
    ui.handle_event(WindowEvent::Resized {
        size: SizeI::new(w, h),
        scale,
    });
    ui.update();
}

fn frame(ui: &mut Ui) -> Scene {
    ui.update();
    ui.paint(Instant::now())
}

fn layers(scene: &Scene) -> Vec<&Layer> {
    scene
        .primitives
        .iter()
        .filter_map(|p| match p {
            Primitive::Layer(l) => Some(l),
            _ => None,
        })
        .collect()
}

fn hovered_by(ui: &mut Ui, x: f32, y: f32, n: NodeRef) -> bool {
    ui.handle_event(WindowEvent::PointerMoved {
        position: PointF::new(x, y),
        modifiers: Modifiers::default(),
    });
    ui.update();
    with_doc(|d| d.state.hovered.first().copied() == n.get())
}

#[test]
fn only_a_transform_makes_a_layer() {
    let dx = signal(0.0_f32);
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(50.0)
                .h(50.0)
                .bg(rgb(0xff0000))
                .dyn_style(move |s| s.translate_x(dx.get())),
        )
    });
    window(&mut ui, 200, 200);
    assert!(layers(&frame(&mut ui)).is_empty());
    dx.set(10.0);
    assert_eq!(layers(&frame(&mut ui)).len(), 1);
    dx.set(0.0);
    assert!(
        layers(&frame(&mut ui)).is_empty(),
        "back to painting it directly"
    );
}

#[test]
fn moving_paints_nothing_again_and_damages_only_where_it_was_and_is() {
    let dx = signal(10.0_f32);
    let block = node_ref();
    let sibling = node_ref();
    let mut ui = Ui::new(move || {
        div()
            .size_full()
            .flex()
            .flex_row()
            .child(
                div()
                    .w(50.0)
                    .h(50.0)
                    .bg(rgb(0xff0000))
                    .node_ref(block)
                    .dyn_style(move |s| s.translate_x(dx.get()))
                    .child(div().w(10.0).h(10.0).bg(rgb(0x00ff00))),
            )
            .child(div().w(30.0).h(30.0).node_ref(sibling))
    });
    window(&mut ui, 400, 200);
    let a = frame(&mut ui);
    let sibling_at = sibling.rect().unwrap();
    dx.set(100.0);
    let b = frame(&mut ui);
    assert!(
        Arc::ptr_eq(&layers(&a)[0].content, &layers(&b)[0].content),
        "the content is what it was"
    );
    assert_eq!(sibling.rect().unwrap(), sibling_at, "layout doesn't know");
    assert_eq!(block.rect().unwrap(), RectI::new(100, 0, 50, 50));
    let d = damage::diff(&a, &b);
    assert!(d.area() <= (55 * 55 * 2) as i64, "{d:?}");
    assert_eq!(d.bounds(), RectI::new(10, 0, 140, 50));
}

#[test]
fn fading_a_layer_is_compositing_it_as_one_image() {
    let fade = signal(1.0_f32);
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(50.0)
                .h(50.0)
                .bg(rgb(0xff0000))
                .translate(1.0, 0.0)
                .dyn_style(move |s| s.opacity(fade.get())),
        )
    });
    window(&mut ui, 200, 200);
    let a = frame(&mut ui);
    fade.set(0.5);
    let b = frame(&mut ui);
    let (la, lb) = (layers(&a)[0], layers(&b)[0]);
    assert!(Arc::ptr_eq(&la.content, &lb.content));
    assert_eq!((lb.opacity * 255.0).round(), 128.0);
    assert_eq!(
        damage::diff(&a, &b).bounds(),
        lb.bounds_on_parent(),
        "it looks different"
    );
    let Primitive::Quad(q) = &lb.content.primitives[0] else {
        panic!("{:?}", lb.content.primitives[0]);
    };
    assert_eq!(q.background, rgb(0xff0000), "not faded by itself");
}

#[test]
fn a_change_inside_damages_only_that_part() {
    let color = signal(0xff0000_u32);
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(200.0)
                .h(200.0)
                .bg(rgb(0xffffff))
                .translate(30.0, 0.0)
                .child(
                    div()
                        .w(10.0)
                        .h(10.0)
                        .dyn_style(move |s| s.bg(rgb(color.get()))),
                ),
        )
    });
    window(&mut ui, 400, 400);
    let a = frame(&mut ui);
    color.set(0x00ff00);
    let b = frame(&mut ui);
    assert_eq!(damage::diff(&a, &b).bounds(), RectI::new(30, 0, 10, 10));
}

#[test]
fn the_pointer_finds_what_is_shown_where_it_is_shown() {
    let spin = signal(0.0_f32);
    let zoom = signal(1.0_f32);
    let block = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .ml(100.0)
                .mt(100.0)
                .w(100.0)
                .h(20.0)
                .node_ref(block)
                .dyn_style(move |s| s.rotate(spin.get()).scale(zoom.get())),
        )
    });
    window(&mut ui, 400, 400);
    frame(&mut ui);
    assert!(hovered_by(&mut ui, 190.0, 110.0, block));
    assert!(!hovered_by(&mut ui, 150.0, 150.0, block));

    // Around its center (150, 110), standing up.
    spin.set(90.0);
    frame(&mut ui);
    assert!(hovered_by(&mut ui, 150.0, 150.0, block));
    assert!(!hovered_by(&mut ui, 190.0, 110.0, block));
    let r = block.rect().unwrap();
    assert_eq!((r.x, r.y, r.width, r.height), (140, 60, 20, 100));

    spin.set(0.0);
    zoom.set(2.0);
    frame(&mut ui);
    assert!(hovered_by(&mut ui, 55.0, 110.0, block), "twice as long");
    assert!(!hovered_by(&mut ui, 45.0, 110.0, block));
}

#[test]
fn something_flattened_away_is_not_there() {
    let zoom = signal(1.0_f32);
    let block = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(100.0)
                .h(100.0)
                .bg(rgb(0xff0000))
                .node_ref(block)
                .dyn_style(move |s| s.scale(zoom.get())),
        )
    });
    window(&mut ui, 200, 200);
    assert!(hovered_by(&mut ui, 50.0, 50.0, block));
    zoom.set(0.0);
    let scene = frame(&mut ui);
    assert!(layers(&scene).is_empty(), "{:?}", scene.primitives);
    assert!(!hovered_by(&mut ui, 50.0, 50.0, block));
    zoom.set(1.0);
    let scene = frame(&mut ui);
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p, Primitive::Quad(_)))
    );
}

#[test]
fn moving_under_a_still_pointer_changes_what_is_hovered() {
    let dx = signal(0.0_f32);
    let hovered = Rc::new(Cell::new(false));
    let seen = hovered.clone();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(50.0)
                .h(50.0)
                .on_hover(move |h| seen.set(h))
                .dyn_style(move |s| s.translate(dx.get(), 1.0)),
        )
    });
    window(&mut ui, 300, 100);
    ui.handle_event(WindowEvent::PointerMoved {
        position: PointF::new(25.0, 25.0),
        modifiers: Modifiers::default(),
    });
    frame(&mut ui);
    assert!(hovered.get());
    dx.set(100.0);
    frame(&mut ui);
    assert!(!hovered.get());
}

#[test]
fn clips_outside_apply_to_the_layer_as_a_whole() {
    let inner = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div().w(100.0).h(100.0).overflow_clip().child(
                div()
                    .w(100.0)
                    .h(100.0)
                    .bg(rgb(0xff0000))
                    .node_ref(inner)
                    .translate(60.0, 0.0),
            ),
        )
    });
    window(&mut ui, 400, 400);
    let scene = frame(&mut ui);
    let l = layers(&scene)[0];
    assert_eq!(l.clip.rect, RectI::new(0, 0, 100, 100));
    assert_eq!(l.bounds_on_parent(), RectI::new(60, 0, 40, 100));
    assert!(hovered_by(&mut ui, 90.0, 50.0, inner));
    assert!(!hovered_by(&mut ui, 110.0, 50.0, inner), "clipped away");
}

#[test]
fn a_translation_between_pixels_settles_on_whole_pixels() {
    let dx = signal(0.0_f32);
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(50.0)
                .h(50.0)
                .bg(rgb(0xff0000))
                .dyn_style(move |s| s.translate_x(dx.get())),
        )
    });
    window(&mut ui, 200, 200);
    dx.set(10.25);
    let moving = frame(&mut ui);
    assert_eq!(
        layers(&moving)[0].transform.e,
        10.25,
        "smooth while it moves"
    );
    assert!(ui.animating(), "needs one more frame");
    let settled = frame(&mut ui);
    assert_eq!(layers(&settled)[0].transform.e, 10.0);
    assert!(!ui.animating());
    assert!(!damage::diff(&moving, &settled).is_empty());
    let again = frame(&mut ui);
    assert!(damage::diff(&settled, &again).is_empty());
    // Moving again goes back to where it really is.
    dx.set(10.5);
    assert_eq!(layers(&frame(&mut ui))[0].transform.e, 10.5);
}

#[test]
fn a_transform_in_scrolled_content_is_a_layer_in_the_layer() {
    let dx = signal(5.0_f32);
    let inside = node_ref();
    let scroller = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(200.0)
                .h(100.0)
                .overflow_y_scroll()
                .node_ref(scroller)
                .child(
                    div().h(500.0).child(
                        div()
                            .mt(50.0)
                            .w(40.0)
                            .h(40.0)
                            .bg(rgb(0xff0000))
                            .node_ref(inside)
                            .dyn_style(move |s| s.translate_x(dx.get())),
                    ),
                ),
        )
    });
    window(&mut ui, 300, 300);
    let a = frame(&mut ui);
    let (outer_a, inner_a) = (layers(&a)[0], layers(&layers(&a)[0].content)[0]);
    dx.set(30.0);
    let b = frame(&mut ui);
    let (outer_b, inner_b) = (layers(&b)[0], layers(&layers(&b)[0].content)[0]);
    assert!(
        !Arc::ptr_eq(&outer_a.content, &outer_b.content),
        "it holds the transform"
    );
    assert!(
        Arc::ptr_eq(&inner_a.content, &inner_b.content),
        "what moves stays"
    );
    assert_eq!(
        damage::diff(&a, &b).bounds(),
        RectI::new(5, 50, 65, 40),
        "only where it was and is"
    );

    // Where it shows follows the scrolling.
    ui.handle_event(WindowEvent::Scroll {
        position: PointF::new(10.0, 10.0),
        delta_x: 0.0,
        delta_y: 30.0,
        modifiers: Modifiers::default(),
        source: ScrollSource::Unknown,
        phase: ScrollPhase::Single,
        time: 0,
    });
    frame(&mut ui);
    assert_eq!(inside.rect().unwrap(), RectI::new(30, 20, 40, 40));
    assert!(hovered_by(&mut ui, 50.0, 40.0, inside));
}

#[test]
fn a_scroller_in_a_transform_is_part_of_its_content() {
    let scroller = node_ref();
    let row = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(100.0)
                .h(50.0)
                .overflow_y_scroll()
                .node_ref(scroller)
                .translate(100.0, 0.0)
                .child(div().h(40.0))
                .child(div().h(40.0).node_ref(row).bg(rgb(0xff0000))),
        )
    });
    window(&mut ui, 300, 300);
    let scene = frame(&mut ui);
    assert_eq!(layers(&scene).len(), 1);
    assert!(layers(&layers(&scene)[0].content).is_empty());
    ui.handle_event(WindowEvent::Scroll {
        position: PointF::new(150.0, 10.0),
        delta_x: 0.0,
        delta_y: 30.0,
        modifiers: Modifiers::default(),
        source: ScrollSource::Unknown,
        phase: ScrollPhase::Single,
        time: 0,
    });
    frame(&mut ui);
    assert_eq!(row.rect().unwrap(), RectI::new(100, 10, 100, 40));
    assert!(hovered_by(&mut ui, 150.0, 20.0, row));
}

/// Twenty rows `row_h` high, of which `row` is the `at`th.
fn rows(row: NodeRef, at: usize, row_h: f32) -> impl Iterator<Item = Div> {
    (0..20).map(move |i| {
        let d = div().h(row_h);
        if i == at { d.node_ref(row) } else { d }
    })
}

/// A scroller 100 by 100 of twenty rows `row_h` high, of which `row` is the `at`th.
fn scroller_of(scroller: NodeRef, row: NodeRef, at: usize, row_h: f32) -> Div {
    div()
        .w(100.0)
        .h(100.0)
        .overflow_y_scroll()
        .node_ref(scroller)
        .children(rows(row, at, row_h))
}

/// `view` in a window 300 by 300.
fn shown<V: IntoView>(view: impl FnOnce() -> V) -> Ui {
    let mut ui = Ui::new(view);
    window(&mut ui, 300, 300);
    frame(&mut ui);
    ui
}

/// The scroller of `scroller_of` in a box styled by `outer`.
fn rows_in(
    outer: impl FnOnce(Div) -> Div + 'static,
    scroller: NodeRef,
    row: NodeRef,
    at: usize,
    row_h: f32,
) -> Ui {
    shown(move || {
        div()
            .size_full()
            .child(outer(div()).child(scroller_of(scroller, row, at, row_h)))
    })
}

/// Scrolls `row` into view, and checks that doing it again moves nothing. How far `scroller` is
/// scrolled then, and the row's rect.
fn scroll_to_row(ui: &mut Ui, scroller: NodeRef, row: NodeRef) -> (PointF, RectI) {
    row.scroll_into_view();
    frame(ui);
    let (scrolled, at) = (scroller.scroll_offset(), row.rect().unwrap());
    row.scroll_into_view();
    frame(ui);
    assert_eq!(scroller.scroll_offset(), scrolled, "where it shows already");
    assert_eq!(row.rect().unwrap(), at);
    (scrolled, at)
}

/// Scrolls the scroller of `rows_in`, with rows 30 high, from `from` until row 10 shows. How far
/// it scrolled, and the row's rect.
fn show_row_10(outer: impl FnOnce(Div) -> Div + 'static, from: f32) -> (PointF, RectI) {
    let (scroller, row) = (node_ref(), node_ref());
    let mut ui = rows_in(outer, scroller, row, 10, 30.0);
    scroller.scroll_to(0.0, from);
    frame(&mut ui);
    assert_eq!(scroller.scroll_offset(), PointF::new(0.0, from));
    scroll_to_row(&mut ui, scroller, row)
}

// Row 10 is at 300..330 in the content. Scrolling counts in the scroller's own pixels, whatever a
// transform makes of them in the window: the row ends at the bottom of the view, 100 high, when
// 230 are scrolled, and starts at its top when 300 are.

#[test]
fn scrolling_into_view_through_a_scale_counts_in_the_scrollers_own_pixels() {
    let (scrolled, at) = show_row_10(|d| d.scale(0.8_f32).transform_origin(0.0, 0.0), 0.0);
    assert_eq!(scrolled, PointF::new(0.0, 230.0));
    // It is at 70..100 then. 0.8 in f32 is a hair more than 0.8, which puts that, and the 100
    // wide, at 56.0000008..80.0000012 and 0..80.0000012 in the window: the row's rect is the
    // whole box around them.
    assert_eq!(at, RectI::new(0, 56, 81, 25));
}

#[test]
fn scrolling_up_into_view_through_a_scale_counts_in_the_scrollers_own_pixels() {
    let (scrolled, _) = show_row_10(|d| d.scale(0.8_f32).transform_origin(0.0, 0.0), 400.0);
    assert_eq!(scrolled, PointF::new(0.0, 300.0));
}

#[test]
fn scrolling_into_view_through_a_scale_above_one_counts_in_the_scrollers_own_pixels() {
    // The row ends half a pixel into the window's, at 412.5.
    let (scrolled, _) = show_row_10(|d| d.scale(1.25_f32).transform_origin(0.0, 0.0), 0.0);
    assert_eq!(scrolled, PointF::new(0.0, 230.0));
}

#[test]
fn scrolling_into_view_through_a_turn_counts_in_the_scrollers_own_pixels() {
    // Turned, the box around the row in the window is larger than the row.
    let (scrolled, _) = show_row_10(|d| d.rotate(30.0_f32), 0.0);
    assert_eq!(scrolled, PointF::new(0.0, 230.0));
}

#[test]
fn scrolling_into_view_through_a_scale_to_nothing_counts_in_the_scrollers_own_pixels() {
    // Then the row shows when the scale grows.
    let (scrolled, _) = show_row_10(|d| d.scale(0.0_f32).transform_origin(0.0, 0.0), 0.0);
    assert_eq!(scrolled, PointF::new(0.0, 230.0));
}

#[test]
fn scrolling_into_view_in_a_scaled_scroller_counts_in_its_own_pixels() {
    let (scroller, row) = (node_ref(), node_ref());
    let mut ui = shown(move || {
        div().size_full().child(
            scroller_of(scroller, row, 10, 30.0)
                .scale(0.8_f32)
                .transform_origin(0.0, 0.0),
        )
    });
    let (scrolled, at) = scroll_to_row(&mut ui, scroller, row);
    assert_eq!(scrolled, PointF::new(0.0, 230.0));
    assert_eq!(at, RectI::new(0, 56, 81, 25));
}

/// A scroller 100 by 100 of twenty columns `column_w` wide and 30 high, of which `column` is the
/// `at`th.
fn columns_of(scroller: NodeRef, column: NodeRef, at: usize, column_w: f32) -> Div {
    div()
        .w(100.0)
        .h(100.0)
        .flex()
        .flex_row()
        .overflow_x_scroll()
        .node_ref(scroller)
        .children((0..20).map(move |i| {
            let d = div().w(column_w).h(30.0).flex_none();
            if i == at { d.node_ref(column) } else { d }
        }))
}

#[test]
fn scrolling_sideways_into_view_through_a_scale_counts_in_the_scrollers_own_pixels() {
    let (scroller, column) = (node_ref(), node_ref());
    let mut ui = shown(move || {
        div().size_full().child(
            div()
                .scale(0.8_f32)
                .transform_origin(0.0, 0.0)
                .child(columns_of(scroller, column, 10, 30.0)),
        )
    });
    let (scrolled, at) = scroll_to_row(&mut ui, scroller, column);
    assert_eq!(scrolled, PointF::new(230.0, 0.0));
    assert_eq!(at, RectI::new(56, 0, 25, 25));
}

#[test]
fn scrolling_into_view_through_a_scale_scrolls_each_scroller_in_its_own_pixels() {
    let (outer, inner, row) = (node_ref(), node_ref(), node_ref());
    // The inner scroller is at 300..400 in the outer one, and row 9 at 270..300 in it.
    let mut ui = shown(move || {
        div().size_full().child(
            div().scale(0.8_f32).transform_origin(0.0, 0.0).child(
                div()
                    .w(100.0)
                    .h(100.0)
                    .overflow_y_scroll()
                    .node_ref(outer)
                    .child(div().h(300.0))
                    .child(scroller_of(inner, row, 9, 30.0))
                    .child(div().h(600.0)),
            ),
        )
    });
    let (scrolled, at) = scroll_to_row(&mut ui, inner, row);
    assert_eq!(scrolled, PointF::new(0.0, 200.0));
    // The row is at 370..400 in the outer scroller then, and at 70..100 in its view when 300 are
    // scrolled.
    assert_eq!(outer.scroll_offset(), PointF::new(0.0, 300.0));
    assert_eq!(at, RectI::new(0, 56, 81, 25));
}

#[test]
fn scrolling_into_view_in_a_scaled_box_in_a_page_counts_each_scroller_in_its_own_pixels() {
    let (page, scroller, row) = (node_ref(), node_ref(), node_ref());
    let mut ui = shown(move || {
        div()
            .w(300.0)
            .h(300.0)
            .overflow_y_scroll()
            .node_ref(page)
            .child(div().h(500.0))
            .child(
                div()
                    .scale(1.25_f32)
                    .transform_origin(0.0, 0.0)
                    .child(scroller_of(scroller, row, 10, 30.0)),
            )
            .child(div().h(1000.0))
    });
    let (scrolled, at) = scroll_to_row(&mut ui, scroller, row);
    assert_eq!(scrolled, PointF::new(0.0, 230.0));
    // The row is at 70..100 in its scroller then, which is 1.25 times as large at 500 in the
    // page: at 587.5..625 there, it ends in the page's view, 300 high, when 325 are scrolled.
    assert_eq!(page.scroll_offset(), PointF::new(0.0, 325.0));
    assert_eq!(at, RectI::new(0, 262, 125, 38));
}

/// A scroller 100 by 100 of a box of twenty rows 30 high, which `inside` makes something of.
fn rows_through(inside: impl FnOnce(Div) -> Div + 'static, scroller: NodeRef, row: NodeRef) -> Ui {
    shown(move || {
        div().size_full().child(
            div()
                .w(100.0)
                .h(100.0)
                .overflow_y_scroll()
                .node_ref(scroller)
                .child(inside(div().children(rows(row, 10, 30.0)))),
        )
    })
}

#[test]
fn scrolling_into_view_through_scales_in_a_scroller_rounds_out_once() {
    let (scroller, row) = (node_ref(), node_ref());
    let scaled = |d: Div| d.scale(1.25_f32).transform_origin(0.0, 0.0);
    let mut ui = rows_through(move |rows| scaled(div()).child(scaled(rows)), scroller, row);
    // 1.25 times 1.25 puts the row at 468.75..515.625, which ends in the view when 416 are
    // scrolled. A box rounded out to whole pixels around one rounded out around the row would
    // end at 517.
    let (scrolled, _) = scroll_to_row(&mut ui, scroller, row);
    assert_eq!(scrolled, PointF::new(0.0, 416.0));
}

#[test]
fn scrolling_into_view_through_turns_in_a_scroller_rounds_out_once() {
    let (scroller, row) = (node_ref(), node_ref());
    let turned = |d: Div, by: f32| d.rotate(by).transform_origin(0.0, 0.0);
    // Turned one way and back, the row is where it would be unturned, but a box around a box
    // around it would be much larger.
    let mut ui = rows_through(
        move |rows| turned(div(), 45.0).child(turned(rows, -45.0)),
        scroller,
        row,
    );
    let (scrolled, _) = scroll_to_row(&mut ui, scroller, row);
    assert_eq!(scrolled, PointF::new(0.0, 230.0));
}

#[test]
fn scrolling_into_view_through_a_move_between_pixels_scrolls_no_further_than_it_must() {
    let (scroller, row) = (node_ref(), node_ref());
    // Row 9 is at 90..100, the bottom of the view, which is half a pixel down: 90.5..100.5.
    let mut ui = rows_in(|d| d.translate(0.0, 0.5), scroller, row, 9, 10.0);
    let before = row.rect().unwrap();
    assert_eq!(before, RectI::new(0, 90, 100, 11));
    row.scroll_into_view();
    frame(&mut ui);
    assert_eq!(row.rect().unwrap(), before, "it shows already");
}

#[test]
fn scrolling_into_view_through_a_move_between_pixels_scrolls_to_the_end() {
    let (scroller, row) = (node_ref(), node_ref());
    // Row 19 ends the content, 200 high. The view, 100 high, is half a pixel down, and rounded out
    // to whole pixels in the window it is 101 high, but it scrolls 100 at most.
    let mut ui = rows_in(|d| d.translate(0.0, 0.5), scroller, row, 19, 10.0);
    let (scrolled, at) = scroll_to_row(&mut ui, scroller, row);
    assert_eq!(scrolled, PointF::new(0.0, 100.0));
    // At 90.5..100.5 in the window, to the bottom of the view.
    assert_eq!(at, RectI::new(0, 90, 100, 11));
    assert_eq!(at.bottom(), scroller.rect().unwrap().bottom());
}

#[test]
fn scrolling_into_view_through_a_move_between_pixels_at_1_25_scrolls_to_the_end() {
    let (scroller, row) = (node_ref(), node_ref());
    let mut ui = rows_in(|d| d.translate(0.0, 2.0), scroller, row, 19, 10.0);
    window_at(&mut ui, 300, 300, Scale(150));
    frame(&mut ui);
    // The move is 2.5 pixels then, the rows 13 high, the content 260 and the view 125, 126 in the
    // window: it scrolls 135 at most, 108 in logical pixels.
    let (scrolled, at) = scroll_to_row(&mut ui, scroller, row);
    assert_eq!(scrolled, PointF::new(0.0, 108.0));
    // At 114.5..127.5 in the window, to the bottom of the view.
    assert_eq!(at, RectI::new(0, 114, 125, 14));
    assert_eq!(at.bottom(), scroller.rect().unwrap().bottom());
}

#[test]
fn scrolling_sideways_into_view_through_a_move_between_pixels_scrolls_to_the_end() {
    let (scroller, column) = (node_ref(), node_ref());
    // The same sideways: column 19 ends the content, 200 wide, in a view half a pixel along.
    let mut ui = shown(move || {
        div().size_full().child(
            div()
                .translate(0.5, 0.0)
                .child(columns_of(scroller, column, 19, 10.0)),
        )
    });
    let (scrolled, at) = scroll_to_row(&mut ui, scroller, column);
    assert_eq!(scrolled, PointF::new(100.0, 0.0));
    // At 90.5..100.5 in the window, to the right edge of the view.
    assert_eq!(at, RectI::new(90, 0, 11, 30));
    assert_eq!(at.right(), scroller.rect().unwrap().right());
}

#[test]
fn transforms_add_up() {
    let block = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div().w(100.0).h(100.0).translate(100.0, 0.0).child(
                div()
                    .w(100.0)
                    .h(100.0)
                    .scale(2.0)
                    .transform_origin(0.0, 0.0)
                    .child(div().ml(10.0).mt(10.0).w(10.0).h(10.0).node_ref(block)),
            ),
        )
    });
    window(&mut ui, 500, 500);
    frame(&mut ui);
    assert_eq!(block.rect().unwrap(), RectI::new(120, 20, 20, 20));
    assert!(hovered_by(&mut ui, 125.0, 25.0, block));
}

#[test]
fn a_transform_makes_a_stacking_context() {
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div().w(100.0).h(100.0).translate(1.0, 0.0).child(
                div()
                    .w(10.0)
                    .h(10.0)
                    .absolute()
                    .z_index(5)
                    .bg(rgb(0x00ff00)),
            ),
        )
    });
    window(&mut ui, 200, 200);
    let scene = frame(&mut ui);
    let l = layers(&scene)[0];
    assert!(
        l.content
            .primitives
            .iter()
            .any(|p| matches!(p, Primitive::Quad(_))),
        "what is above in the transform stays in it"
    );
}

#[test]
fn selecting_text_goes_through_the_transform() {
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .ml(100.0)
                .w(100.0)
                .h(20.0)
                .scale_x(2.0)
                .transform_origin(0.0, 0.0)
                .child(text("abcdefghij")),
        )
    });
    window(&mut ui, 500, 100);
    frame(&mut ui);
    let found = |x: f32| {
        with_doc(|d| selection::hit_text_point(d, PointF::new(x, 5.0)).map(|t| t.offset)).unwrap()
    };
    let in_text = |x: f32| {
        with_doc(|d| {
            let id = d
                .preorder()
                .into_iter()
                .find(|i| d.get(*i).unwrap().is_text())
                .unwrap();
            let NodeKind::Text(t) = &d.get(id).unwrap().kind else {
                unreachable!()
            };
            t.layout.hit(x, 5.0).0
        })
    };
    for local in [3.0, 15.0, 30.0, 45.0] {
        // Twice as far from where the text starts.
        assert_eq!(found(100.0 + local * 2.0), in_text(local), "{local}");
    }
    assert!(
        in_text(30.0) > 0 && in_text(30.0) != found(130.0),
        "the test tells them apart"
    );
}

#[test]
fn a_field_in_a_transform_puts_the_caret_where_it_is_clicked() {
    let value = signal("abcdefghij".to_string());
    let field = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .translate(200.0, 50.0)
                .w(200.0)
                .child(text_input().w(200.0).node_ref(field).value(value)),
        )
    });
    window(&mut ui, 600, 200);
    frame(&mut ui);
    let r = field.rect().unwrap();
    assert_eq!((r.x, r.y), (200, 50));
    for pressed in [true, false] {
        ui.handle_event(WindowEvent::PointerButton {
            position: PointF::new(r.right() as f32 - 1.0, r.y as f32 + 5.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
            time: 0,
        });
    }
    frame(&mut ui);
    let focus = with_doc(|d| d.get(field.get().unwrap()).unwrap().edit().unwrap().focus);
    assert_eq!(focus, 10, "past the end of the text");
}

fn faded_layers(scene: &Scene) -> usize {
    layers(scene).len()
}

#[test]
fn only_what_could_show_through_itself_is_faded_as_one_image() {
    let frame_of = |view: Div| {
        let mut ui = Ui::new(move || div().size_full().child(view));
        window(&mut ui, 300, 300);
        frame(&mut ui)
    };
    let one = |s: Div| s.w(50.0).h(50.0).opacity(0.5);
    let color = rgb(0xff0000);
    for (what, view, wanted) in [
        ("nothing", one(div()), 0),
        ("a box", one(div().bg(color)), 0),
        ("text", one(div().child(text("a\nb"))), 0),
        (
            "a box in a box",
            one(div().child(div().w(9.0).h(9.0).bg(color))),
            0,
        ),
        ("a box with text", one(div().bg(color).child(text("a"))), 1),
        ("a shadow and a box", one(div().bg(color).shadow_md()), 1),
        (
            "two boxes",
            one(div()
                .child(div().bg(color).h(9.0))
                .child(div().bg(color).h(9.0))),
            1,
        ),
        ("a field", one(div().child(text_input().w(30.0))), 1),
    ] {
        assert_eq!(faded_layers(&frame_of(view)), wanted, "{what}");
    }
}

#[test]
fn fading_paints_nothing_again_and_moves_nothing() {
    let fade = signal(0.8_f32);
    let (a, under) = (node_ref(), node_ref());
    let mut ui = Ui::new(move || {
        div()
            .size_full()
            .child(
                div()
                    .w(100.0)
                    .h(100.0)
                    .bg(rgb(0xff0000))
                    .node_ref(a)
                    .dyn_style(move |s| s.opacity(fade.get()))
                    .child(text("x")),
            )
            .child(div().w(10.0).h(10.0).node_ref(under))
    });
    window(&mut ui, 300, 300);
    let first = frame(&mut ui);
    fade.set(0.4);
    let second = frame(&mut ui);
    assert!(Arc::ptr_eq(
        &layers(&first)[0].content,
        &layers(&second)[0].content
    ));
    assert_eq!((layers(&second)[0].opacity * 255.0).round(), 102.0);
    assert!(hovered_by(&mut ui, 50.0, 50.0, a) || with_doc(|d| d.state.hovered.len() > 1));

    // Too small a change for 8 bits shows the same.
    fade.set(0.4 + 0.0005);
    let third = frame(&mut ui);
    assert!(damage::diff(&second, &third).is_empty());

    // In and out of being a layer, without anything moving.
    let at = a.rect().unwrap();
    let (space, abs_of_child) = with_doc(|d| {
        let n = d.get(a.get().unwrap()).unwrap();
        (n.space, d.get(n.children[0]).unwrap().abs)
    });
    fade.set(1.0);
    let opaque = frame(&mut ui);
    assert!(layers(&opaque).is_empty());
    assert_eq!(a.rect().unwrap(), at);
    with_doc(|d| {
        let n = d.get(a.get().unwrap()).unwrap();
        assert_eq!(n.space, space);
        assert_eq!(d.get(n.children[0]).unwrap().abs, abs_of_child);
    });
}

#[test]
fn what_is_inside_a_faded_layer_stays_up_to_date() {
    let dx = signal(1.0_f32);
    let scroller = node_ref();
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div()
                .w(200.0)
                .h(200.0)
                .opacity(0.5)
                .bg(rgb(0xffffff))
                .child(
                    div()
                        .w(50.0)
                        .h(50.0)
                        .bg(rgb(0xff0000))
                        .dyn_style(move |s| s.translate_x(dx.get())),
                )
                .child(
                    div()
                        .h(60.0)
                        .overflow_y_scroll()
                        .node_ref(scroller)
                        .child(div().h(500.0).bg(rgb(0x00ff00))),
                ),
        )
    });
    window(&mut ui, 300, 300);
    let inner = |s: &Scene| -> Vec<(f64, i32)> {
        layers(&layers(s)[0].content)
            .iter()
            .map(|l| (l.transform.e, l.origin.y))
            .collect()
    };
    let a = frame(&mut ui);
    dx.set(20.0);
    let b = frame(&mut ui);
    assert_ne!(inner(&a), inner(&b), "a transform inside moved");
    ui.handle_event(WindowEvent::Scroll {
        position: PointF::new(50.0, 80.0),
        delta_x: 0.0,
        delta_y: 30.0,
        modifiers: Modifiers::default(),
        source: ScrollSource::Unknown,
        phase: ScrollPhase::Single,
        time: 0,
    });
    let c = frame(&mut ui);
    assert_ne!(inner(&b), inner(&c), "scrolled inside");
    assert!(!damage::diff(&b, &c).is_empty());
}

#[test]
fn a_faded_layer_in_scrolled_content_shows_its_fading() {
    let fade = signal(0.5_f32);
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div().h(100.0).overflow_y_scroll().child(
                div().h(500.0).child(
                    div()
                        .h(50.0)
                        .bg(rgb(0xff0000))
                        .dyn_style(move |s| s.opacity(fade.get()))
                        .child(text("x")),
                ),
            ),
        )
    });
    window(&mut ui, 300, 300);
    let opacity = |s: &Scene| layers(&layers(s)[0].content)[0].opacity;
    let a = frame(&mut ui);
    assert_eq!((opacity(&a) * 255.0).round(), 128.0);
    fade.set(0.2);
    let b = frame(&mut ui);
    assert_eq!((opacity(&b) * 255.0).round(), 51.0);
    assert!(!damage::diff(&a, &b).is_empty());
}

#[test]
fn a_layer_is_no_bigger_than_what_can_be_seen_of_what_it_draws() {
    // A shadow that has gone: the node's bounds stay generous until it is positioned again.
    let shadow = signal(true);
    let build = move |s: Div| {
        s.w(50.0)
            .h(50.0)
            .bg(rgb(0xff0000))
            .dyn_style(move |st| if shadow.get() { st.shadow_lg() } else { st })
            .child(div().w(9.0).h(9.0).bg(rgb(0x00ff00)))
    };
    let mut ui = Ui::new(move || {
        div()
            .size_full()
            .child(build(div()).translate(100.0, 0.0))
            .child(build(div()).opacity(0.5))
    });
    window(&mut ui, 400, 300);
    frame(&mut ui);
    shadow.set(false);
    let scene = frame(&mut ui);
    let [moved, faded] = layers(&scene)[..] else {
        panic!();
    };
    assert_eq!(moved.bounds, RectI::new(0, 0, 50, 50));
    assert_eq!(faded.bounds, RectI::new(0, 50, 50, 50));

    // What clips a faded layer limits what the renderer keeps of it.
    let mut ui = Ui::new(move || {
        div().size_full().child(
            div().w(100.0).h(40.0).overflow_clip().child(
                div()
                    .w(100.0)
                    .h(100.0)
                    .opacity(0.5)
                    .bg(rgb(0xff0000))
                    .child(div().w(100.0).h(100.0).bg(rgb(0x00ff00))),
            ),
        )
    });
    window(&mut ui, 400, 300);
    let scene = frame(&mut ui);
    assert_eq!(layers(&scene)[0].clip.rect, RectI::new(0, 0, 100, 40));
    assert_eq!(
        layers(&scene)[0].bounds_on_parent(),
        RectI::new(0, 0, 100, 40)
    );
}
