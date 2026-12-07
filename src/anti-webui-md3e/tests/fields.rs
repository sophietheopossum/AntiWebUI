//! Autocomplete fields and date fields, and what text fields tell of what is typed. See
//! `docs/design/20-md3e-components.md`. Each test runs on a thread of its own, and the density
//! belongs to the thread.

mod common;

use anti_webui::core::Ui;
use anti_webui::core::event::{
    KeyEvent, Modifiers, NamedKey, ScrollPhase, ScrollSource, WindowEvent,
};
use anti_webui::core::geometry::{PointF, PointI, RectI};
use anti_webui::core::platform::{PlatformRequest, PopupParams};
use anti_webui::core::scene::{Quad, Scene};
use anti_webui::core::tree::{NodeKind, with_doc};
use anti_webui::prelude::*;
use anti_webui_md3e::components::{
    AutocompleteStyle, Date, DateFieldStyle, DateFormat, DatePickerStyle, EnterTakes, Suggestion,
    TextFieldStyle, autocomplete_field, date_field, date_picker, outlined_text_field, suggestion,
};
use anti_webui_md3e::{Density, set_density};
use common::*;
use std::time::{Duration, Instant};

/// Types `text` into what has the focus, a key at a time.
fn type_in(ui: &mut Ui, text: &str) {
    for c in text.chars() {
        for pressed in [true, false] {
            ui.handle_event(WindowEvent::Key(KeyEvent {
                key: Key::Character(c.to_string()),
                text: pressed.then(|| c.to_string()),
                modifiers: Modifiers::default(),
                pressed,
                repeat: false,
            }));
        }
        ui.update();
    }
}

/// Where a platform with room for it puts popup `p`, as `headless` does: a bubble where the core
/// says, anything else beside its anchor. Only the placements these fields use.
fn place(p: &PopupParams) -> PointI {
    if let Some(at) = p.position {
        return at;
    }
    assert_eq!(p.placement, Placement::BelowStart);
    PointI::new(
        p.anchor.x - p.geometry.x,
        p.anchor.bottom() + p.gap - p.geometry.y,
    )
}

/// A window with a field in it at (20, 20), and the popup it shows, if one: shown by a platform
/// with room for it as soon as it is asked for, and gone when it is closed.
struct Window {
    ui: Ui,
    popup: Option<PopupParams>,
}

impl Window {
    fn new(view: impl FnOnce() -> Div + 'static) -> Self {
        let mut w = Window {
            ui: start_ui(move || div().size_full().p(20.0_f32).child(view())),
            popup: None,
        };
        w.settle();
        w
    }

    /// Answers what the window asked of the platform about popups.
    fn sync(&mut self) {
        self.ui.update();
        for request in self.ui.take_requests() {
            match request {
                PlatformRequest::ShowPopup(p) | PlatformRequest::UpdatePopup(p) => {
                    let origin = place(&p);
                    self.ui.handle_event(WindowEvent::PopupConfigured {
                        id: p.id,
                        origin,
                        size: p.wanted,
                    });
                    self.popup = Some(p);
                }
                PlatformRequest::ClosePopup(id)
                    if self.popup.as_ref().is_some_and(|p| p.id == id) =>
                {
                    self.popup = None;
                }
                _ => {}
            }
        }
        self.ui.update();
    }

    /// Plays frames until it is at rest, and gives what the popup shows, if one is up.
    fn settle(&mut self) -> Option<Scene> {
        self.sync();
        let start = Instant::now();
        let mut frame = None;
        for t in (0..=1500).step_by(8) {
            let now = start + Duration::from_millis(t);
            self.ui.animate(now);
            self.sync();
            frame = Some(self.ui.paint_frame(now));
        }
        let id = self.popup.as_ref()?.id;
        frame?
            .popups
            .into_iter()
            .find(|(p, _)| *p == id)
            .map(|(_, s)| s)
    }

    fn open(&mut self) -> bool {
        self.sync();
        self.popup.is_some()
    }

    /// Where the popup's content is in the window: its top left.
    fn content(&self) -> (f32, f32) {
        let p = self.popup.as_ref().expect("a popup");
        let at = place(p);
        ((at.x + p.geometry.x) as f32, (at.y + p.geometry.y) as f32)
    }

    fn click(&mut self, x: f32, y: f32) {
        click(&mut self.ui, x, y);
        self.sync();
    }

    fn key(&mut self, k: NamedKey) {
        key(&mut self.ui, k);
        self.sync();
    }

    fn type_in(&mut self, text: &str) {
        type_in(&mut self.ui, text);
        self.sync();
    }
}

const FRUIT: [&str; 6] = [
    "Apple",
    "Apricot",
    "Banana",
    "Blackberry",
    "Cherry",
    "Grape",
];

/// The fruit whose names have `typed` in them, in that order, each known by its number.
fn fruit(typed: &str) -> Vec<Suggestion<usize>> {
    let typed = typed.to_lowercase();
    FRUIT
        .iter()
        .enumerate()
        .filter(|(_, name)| name.to_lowercase().contains(&typed))
        .map(|(i, name)| suggestion(i, *name))
        .collect()
}

/// An autocomplete field of fruit, with what it took and what Enter gave its field.
struct Picker {
    w: Window,
    value: Signal<String>,
    taken: Signal<Vec<usize>>,
    submitted: Signal<Vec<String>>,
}

impl Picker {
    fn new(
        style: impl FnOnce(AutocompleteStyle<usize>) -> AutocompleteStyle<usize> + 'static,
    ) -> Self {
        Self::suggesting(fruit, style)
    }

    fn suggesting(
        suggest: impl Fn(&str) -> Vec<Suggestion<usize>> + 'static,
        style: impl FnOnce(AutocompleteStyle<usize>) -> AutocompleteStyle<usize> + 'static,
    ) -> Self {
        let value = signal(String::new());
        let taken = signal(Vec::new());
        let submitted = signal(Vec::new());
        let w = Window::new(move || {
            let field = TextFieldStyle::new()
                .label("Fruit")
                .on_submit(move |s| submitted.update(|v| v.push(s.to_string())));
            let style = style(
                AutocompleteStyle::new()
                    .field(field)
                    .on_take(move |i| taken.update(|v| v.push(*i))),
            );
            div().child(autocomplete_field(
                value,
                move || value.with(|typed| suggest(typed)),
                style,
            ))
        });
        Picker {
            w,
            value,
            taken,
            submitted,
        }
    }

    /// Gives the field the focus, with a press on it.
    fn focus(&mut self) {
        self.w.click(120.0, 48.0);
    }

    /// The middle of row `i` of the list, which has rows `height` high and 2 between them.
    fn row(&self, i: usize, height: f32) -> (f32, f32) {
        let (x, y) = self.w.content();
        (x + 30.0, y + 2.0 + i as f32 * (height + 2.0) + height / 2.0)
    }
}

/// The rows of a list in what its popup shows: the boxes of a menu's color as wide as the field
/// less 4 on each side.
fn rows(scene: &Scene, width: i32) -> Vec<Quad> {
    all_boxes(scene)
        .into_iter()
        .filter(|q| q.rect.width == width - 8 && q.background == C.surface_container_low.snapped())
        .collect()
}

/// How many state layers a scene draws, in the layers in it too: one on a row the pointer is over.
fn state_layers(scene: &Scene) -> usize {
    use anti_webui::core::scene::Primitive;
    scene
        .primitives
        .iter()
        .map(|p| match p {
            Primitive::Shader(_) => 1,
            Primitive::Layer(l) => state_layers(&l.content),
            _ => 0,
        })
        .sum()
}

/// The ring the keys draw on a row, if one has it.
fn ring(scene: &Scene) -> Option<Quad> {
    all_boxes(scene)
        .into_iter()
        .find(|q| q.border_color == C.focus_indicator.snapped() && q.border_widths[0] > 0)
}

#[test]
fn typing_opens_the_list_and_enter_without_the_arrows_keeps_the_text() {
    let mut p = Picker::new(|s| s);
    p.focus();
    assert!(!p.w.open(), "not before something is typed");
    p.w.type_in("ap");
    let scene = p.w.settle().expect("the list");
    assert_eq!(rows(&scene, 280).len(), 3, "Apple, Apricot and Grape");
    assert!(ring(&scene).is_none(), "nothing reached yet");
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "ap");
    assert!(p.taken.get().is_empty());
    assert_eq!(
        p.submitted.get(),
        vec!["ap".to_string()],
        "the field's own Enter"
    );
    assert!(!p.w.open(), "Enter closes the list");
}

#[test]
fn down_then_enter_takes_the_first() {
    let mut p = Picker::new(|s| s);
    p.focus();
    p.w.type_in("ap");
    p.w.settle();
    p.w.key(NamedKey::ArrowDown);
    let scene = p.w.settle().expect("the list");
    let lit = ring(&scene).expect("the first row lit");
    let first = rows(&scene, 280)[0].rect;
    assert_eq!(lit.rect.y, first.y, "on the first row");
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Apple");
    assert_eq!(p.taken.get(), vec![0]);
    assert!(p.submitted.get().is_empty(), "Enter took the suggestion");
    assert!(!p.w.open());
    // The caret is after what was taken: typing goes on from there.
    p.w.type_in("s");
    assert_eq!(p.value.get(), "Apples");
}

#[test]
fn up_from_the_first_goes_back_to_what_is_typed() {
    let mut p = Picker::new(|s| s);
    p.focus();
    p.w.type_in("ap");
    p.w.settle();
    p.w.key(NamedKey::ArrowDown);
    p.w.key(NamedKey::ArrowDown);
    p.w.key(NamedKey::ArrowUp);
    p.w.key(NamedKey::ArrowUp);
    assert!(ring(&p.w.settle().expect("the list")).is_none());
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "ap");
    assert!(p.taken.get().is_empty());
}

#[test]
fn hovering_a_row_does_not_move_the_highlight() {
    let mut p = Picker::new(|s| s);
    p.focus();
    p.w.type_in("ap");
    let away = state_layers(&p.w.settle().expect("the list"));
    let (x, y) = p.row(1, 44.0);
    pointer_at(&mut p.w.ui, x, y);
    let scene = p.w.settle().expect("the list");
    assert_eq!(state_layers(&scene), away + 1, "the row shows the hover");
    assert!(ring(&scene).is_none(), "a hover is no highlight");
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "ap", "the hovered row is not taken");
    assert!(p.taken.get().is_empty());

    // Under a pointer that rests on the second row, Down still goes to the first.
    let mut p = Picker::new(|s| s);
    p.focus();
    p.w.type_in("ap");
    p.w.settle();
    let (x, y) = p.row(1, 44.0);
    pointer_at(&mut p.w.ui, x, y);
    p.w.settle();
    p.w.key(NamedKey::ArrowDown);
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Apple");
    assert_eq!(p.taken.get(), vec![0]);
}

#[test]
fn a_click_takes_a_suggestion() {
    let mut p = Picker::new(|s| s);
    p.focus();
    p.w.type_in("ap");
    p.w.settle();
    let (x, y) = p.row(2, 44.0);
    p.w.click(x, y);
    assert_eq!(p.value.get(), "Grape");
    assert_eq!(p.taken.get(), vec![5]);
    assert!(!p.w.open());
}

#[test]
fn escape_closes_the_list_keeps_the_text_and_goes_on_only_once_it_is_closed() {
    let around = signal(0);
    let value = signal(String::new());
    let mut w = Window::new(move || {
        div()
            .on_key_down(move |e| {
                if matches!(e.key, Key::Named(NamedKey::Escape)) {
                    around.update(|n| *n += 1);
                }
            })
            .child(autocomplete_field(
                value,
                move || value.with(|typed| fruit(typed)),
                AutocompleteStyle::new(),
            ))
    });
    w.click(120.0, 48.0);
    w.type_in("ap");
    w.settle();
    assert!(w.open());
    w.key(NamedKey::Escape);
    assert!(!w.open());
    assert_eq!(value.get(), "ap");
    assert_eq!(around.get(), 0, "the list had it");
    w.key(NamedKey::Escape);
    assert_eq!(
        around.get(),
        1,
        "what is around the field has it once the list is closed"
    );
    // Down opens it again, on the first.
    w.key(NamedKey::ArrowDown);
    assert!(w.open());
    w.key(NamedKey::Enter);
    assert_eq!(value.get(), "Apple");
}

#[test]
fn suggestions_that_come_later_show_and_put_the_highlight_back() {
    let answers = signal(Vec::<&'static str>::new());
    let mut p = Picker::suggesting(
        move |_| {
            answers
                .get()
                .into_iter()
                .enumerate()
                .map(|(i, s)| suggestion(i, s).trailing(format!("×{}", i + 1)))
                .collect()
        },
        |s| s,
    );
    p.focus();
    p.w.type_in("x");
    assert!(!p.w.open(), "nothing to suggest yet");
    answers.set(vec!["One", "Two"]);
    let scene = p.w.settle().expect("the answer shows");
    assert_eq!(rows(&scene, 280).len(), 2);
    p.w.key(NamedKey::ArrowDown);
    p.w.key(NamedKey::ArrowDown);
    assert!(ring(&p.w.settle().unwrap()).is_some());
    answers.set(vec!["Three", "Four", "Five"]);
    let scene = p.w.settle().expect("the new answer shows");
    assert_eq!(rows(&scene, 280).len(), 3);
    assert!(ring(&scene).is_none(), "what the arrows reached is gone");
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "x");
    assert!(p.taken.get().is_empty());
}

#[test]
fn the_list_is_capped_and_scrolls_to_keep_the_highlight_in_view() {
    let names: Vec<String> = (0..30).map(|i| format!("Item {i}")).collect();
    let mut p = Picker::suggesting(
        move |_| {
            names
                .iter()
                .enumerate()
                .map(|(i, n)| suggestion(i, n.clone()))
                .collect()
        },
        |s| s.max_height(200.0),
    );
    p.focus();
    p.w.type_in("i");
    p.w.settle();
    let popup = p.w.popup.clone().expect("the list");
    assert!(popup.wanted.height <= 200, "{:?}", popup.wanted);
    for _ in 0..10 {
        p.w.key(NamedKey::ArrowDown);
    }
    let scene = p.w.settle().expect("the list");
    let lit = ring(&scene).expect("the tenth row lit");
    let g = popup.geometry;
    assert!(
        lit.rect.y >= g.y && lit.rect.bottom() <= g.y + popup.wanted.height,
        "{:?} in a box {} high at {:?}",
        lit.rect,
        popup.wanted.height,
        g
    );
    // Ten rows of 44 and the room between them are more than 200: it scrolled.
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Item 9");
}

#[test]
fn rows_are_a_menu_s_rows_compact_or_not() {
    let height = |compact: bool| {
        if compact {
            set_density(Density::Compact);
        }
        let mut p = Picker::new(|s| s);
        p.focus();
        p.w.type_in("ap");
        let scene = p.w.settle().expect("the list");
        let rows = rows(&scene, 280);
        assert_eq!(rows.len(), 3);
        rows[0].rect.height
    };
    assert_eq!(height(false), 44);
    assert_eq!(height(true), 32);
}

#[test]
fn enter_can_take_the_first_and_the_list_can_open_with_the_focus() {
    let mut p = Picker::new(|s| s.enter_takes(EnterTakes::First).open_on_focus());
    p.focus();
    let scene = p.w.settle().expect("open with the focus");
    assert_eq!(rows(&scene, 280).len(), 6, "every fruit");
    p.w.type_in("b");
    let scene = p.w.settle().expect("the list");
    let lit = ring(&scene).expect("the first lit");
    assert_eq!(lit.rect.y, rows(&scene, 280)[0].rect.y);
    p.w.key(NamedKey::ArrowUp);
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Banana", "Up stays on the first");
    assert_eq!(p.taken.get(), vec![2]);
    // Closed, a press on the field opens it again.
    assert!(!p.w.open());
    p.focus();
    assert!(p.w.open());
}

/// The list's own box, in what its popup shows: of a menu's color, and as wide as the field.
fn list_box(scene: &Scene, width: i32) -> RectI {
    all_boxes(scene)
        .into_iter()
        .find(|q| q.rect.width == width && q.background == C.surface_container_low.snapped())
        .expect("the list")
        .rect
}

/// Thirty items, whatever is typed.
fn thirty(_: &str) -> Vec<Suggestion<usize>> {
    (0..30)
        .map(|i| suggestion(i, format!("Item {i}")))
        .collect()
}

#[test]
fn a_list_can_be_so_many_rows_high_compact_or_not() {
    let high = |compact: bool, suggest: fn(&str) -> Vec<Suggestion<usize>>| {
        if compact {
            set_density(Density::Compact);
        }
        let mut p = Picker::suggesting(suggest, |s| s.max_rows(3));
        p.focus();
        p.w.type_in("ap");
        let scene = p.w.settle().expect("the list");
        list_box(&scene, 280).height
    };
    // Three rows and the room around them, or as many as there are when there are fewer.
    assert_eq!(high(false, thirty), 3 * 44 + 4 * 2);
    assert_eq!(high(false, fruit), 3 * 44 + 4 * 2);
    assert_eq!(
        high(false, |_| fruit("rr")),
        2 * 44 + 3 * 2,
        "Blackberry and Cherry"
    );
    assert_eq!(high(true, thirty), 3 * 32 + 4 * 2);
}

#[test]
fn the_rows_of_a_list_that_scrolls_keep_clear_of_its_thumb() {
    let mut p = Picker::suggesting(thirty, |s| s.max_rows(4));
    p.focus();
    p.w.type_in("i");
    p.w.key(NamedKey::ArrowDown);
    let scene = p.w.settle().expect("the list");
    let list = list_box(&scene, 280);
    // The toolkit's thumb, 6 wide and 2 in from the list's right edge.
    let thumb = all_boxes(&scene)
        .into_iter()
        .find(|q| q.rect.width == 6 && q.rect.right() == list.right() - 2)
        .expect("the thumb")
        .rect;
    let lit = ring(&scene).expect("the first row lit").rect;
    assert_eq!(lit.x, list.x + 4);
    assert_eq!(lit.right(), thumb.x - 2, "the ring is clear of the thumb");
    // In a list that does not scroll the rows are 4 in from both sides, and there is no thumb.
    let mut p = Picker::new(|s| s.max_rows(4));
    p.focus();
    p.w.type_in("ap");
    let scene = p.w.settle().expect("the list");
    assert_eq!(rows(&scene, 280).len(), 3);
    assert!(
        !all_boxes(&scene).iter().any(|q| q.rect.width == 6),
        "no thumb"
    );
}

#[test]
fn what_ends_a_row_can_be_in_another_family() {
    let mut p = Picker::suggesting(
        |typed| {
            fruit(typed)
                .into_iter()
                .map(|s| s.trailing("x12"))
                .collect()
        },
        |s| s.trailing_font_family("monospace"),
    );
    p.focus();
    p.w.type_in("ap");
    let scene = p.w.settle().expect("the list");
    assert_eq!(fonts_of(&scene, 5), vec![ROBOTO_FLEX; 2], "Apple and Grape");
    let counts = fonts_of(&scene, 3);
    assert_eq!(counts.len(), 3);
    assert!(
        counts.iter().all(|&f| f != ROBOTO_FLEX),
        "the counts are not in Roboto Flex"
    );
}

#[test]
fn the_list_closes_when_the_field_loses_the_focus() {
    let mut p = Picker::new(|s| s);
    p.focus();
    p.w.type_in("ap");
    assert!(p.w.open());
    p.w.click(900.0, 700.0);
    assert!(!p.w.open());
    assert_eq!(p.value.get(), "ap");
}

#[test]
fn a_field_tells_what_is_typed_and_when_it_has_the_focus() {
    let value = signal(String::new());
    let heard = signal(Vec::<String>::new());
    let focus = signal(Vec::<bool>::new());
    let mut w = Window::new(move || {
        div().child(outlined_text_field(
            value,
            TextFieldStyle::new()
                .on_input(move |s| heard.update(|h| h.push(s.to_string())))
                .on_input(move |s| heard.update(|h| h.push(format!("again {s}"))))
                .on_focus_change(move |on| focus.update(|f| f.push(on))),
        ))
    });
    w.click(120.0, 48.0);
    w.type_in("a");
    value.set("from code".to_string());
    w.settle();
    w.click(900.0, 700.0);
    assert_eq!(heard.get(), vec!["a".to_string(), "again a".to_string()]);
    assert_eq!(focus.get(), vec![true, false]);
}

/// The texts the window shows.
fn texts() -> Vec<String> {
    with_doc(|d| {
        d.nodes
            .iter()
            .filter(|(_, node)| node.visible)
            .filter_map(|(_, node)| match &node.kind {
                NodeKind::Text(t) => Some(t.text.clone()),
                _ => None,
            })
            .collect()
    })
}

#[test]
fn a_field_says_what_its_complaint_says_below_it_in_the_error_colors() {
    let value = signal(String::new());
    let (first, second) = (signal(None::<&str>), signal(None::<&str>));
    let (plain_h, plain_said) = (signal(0.0f32), signal(None::<&str>));
    let mut ui = start_ui(move || {
        div()
            .flex()
            .flex_col()
            .items_start()
            .child(
                outlined_text_field(
                    value,
                    TextFieldStyle::new()
                        .label("Amount")
                        .complaint(move || first.get().map(str::to_string))
                        .complaint(move || second.get().map(str::to_string)),
                )
                .on_resized(move |_, h| plain_h.set(h)),
            )
            .child(outlined_text_field(
                signal(String::new()),
                TextFieldStyle::new()
                    .label("Rate")
                    .supporting(|| "In percent".to_string())
                    .complaint(move || plain_said.get().map(str::to_string)),
            ))
    });
    let errors = |scene: &Scene| {
        glyphs(scene)
            .iter()
            .filter(|g| g.color == C.error.snapped())
            .count()
    };
    let scene = settle(&mut ui);
    assert_eq!(errors(&scene), 0);
    let quiet = plain_h.get();
    assert_eq!(quiet, 56.0, "no room for words there are none of");
    assert!(texts().contains(&"In percent".to_string()));
    first.set(Some("Too big"));
    let scene = settle(&mut ui);
    assert!(texts().contains(&"Too big".to_string()));
    assert_eq!(errors(&scene), 2, "the label and the words below");
    assert!(plain_h.get() > quiet);
    // The first that says something is said.
    second.set(Some("Too small"));
    settle(&mut ui);
    assert!(texts().contains(&"Too big".to_string()));
    assert!(!texts().contains(&"Too small".to_string()));
    first.set(None);
    settle(&mut ui);
    assert!(texts().contains(&"Too small".to_string()));
    second.set(None);
    let scene = settle(&mut ui);
    assert_eq!(errors(&scene), 0);
    assert_eq!(plain_h.get(), quiet);
    // In the place of a supporting line.
    plain_said.set(Some("Not a rate"));
    let scene = settle(&mut ui);
    assert!(texts().contains(&"Not a rate".to_string()));
    assert!(!texts().contains(&"In percent".to_string()));
    assert_eq!(errors(&scene), 2);
}

#[test]
fn dates_are_read_in_both_forms_and_only_when_they_are_dates() {
    let d = Some(Date::new(2026, 12, 7));
    assert_eq!(Date::parse("7/12/2026"), d);
    assert_eq!(Date::parse("07/12/2026"), d);
    assert_eq!(Date::parse(" 7/12/2026 "), d);
    assert_eq!(Date::parse("2026-12-07"), d);
    assert_eq!(Date::parse("29/2/2024"), Some(Date::new(2024, 2, 29)));
    for wrong in [
        "31/2/2026",
        "2026-02-31",
        "29/2/2025",
        "0/1/2026",
        "1/13/2026",
        "1/1/0000",
        "2026-2-7",
        "7/12/26",
        "7-12-2026",
        "+7/12/2026",
        "7/12/2026/1",
        "2026-12-07-1",
        "",
        "today",
    ] {
        assert_eq!(Date::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn dates_are_written_as_their_format_says_and_read_back() {
    let d = Date::new(2026, 3, 9);
    assert_eq!(DateFormat::Iso.write(d), "2026-03-09");
    assert_eq!(DateFormat::DayMonthYear.write(d), "9/3/2026");
    assert_eq!(DateFormat::default(), DateFormat::Iso);
    // A year before 1000 has its four digits in both, as they are read.
    let early = Date::new(999, 1, 2);
    assert_eq!(DateFormat::Iso.write(early), "0999-01-02");
    assert_eq!(DateFormat::DayMonthYear.write(early), "2/1/0999");
    for format in [DateFormat::Iso, DateFormat::DayMonthYear] {
        for date in [d, early] {
            assert_eq!(Date::parse(&format.write(date)), Some(date), "{format:?}");
        }
    }
}

/// A date field writing d/M/yyyy, with today on 7/12/2026 and weeks from `first_weekday`, and what
/// Enter gave it.
struct Dated {
    w: Window,
    value: Signal<String>,
    submitted: Signal<Vec<String>>,
}

fn dated(start: &str, calendar: DatePickerStyle) -> Dated {
    let value = signal(start.to_string());
    let submitted = signal(Vec::new());
    let w = Window::new(move || {
        div().child(date_field(
            value,
            DateFieldStyle::new()
                .format(DateFormat::DayMonthYear)
                .calendar(calendar)
                .field(
                    TextFieldStyle::new()
                        .label("Date")
                        .on_submit(move |s| submitted.update(|v| v.push(s.to_string()))),
                ),
        ))
    });
    Dated {
        w,
        value,
        submitted,
    }
}

/// Whether the field shows that what it holds is not a date: its outline and the line below it
/// in the error color.
fn complains(w: &mut Window) -> bool {
    let start = Instant::now();
    let mut scene = None;
    for t in (0..=1500).step_by(8) {
        let now = start + Duration::from_millis(t);
        w.ui.animate(now);
        w.ui.update();
        scene = Some(w.ui.paint(now));
    }
    glyphs(&scene.unwrap())
        .iter()
        .any(|g| g.color == C.error.snapped())
}

#[test]
fn a_date_field_says_what_is_typed_is_not_a_date_once_it_is_entered() {
    let mut d = dated("", DatePickerStyle::new());
    d.w.click(120.0, 48.0);
    assert!(!complains(&mut d.w), "an empty field is no error");
    d.w.type_in("31/2/2026");
    assert!(!complains(&mut d.w), "not while typing");
    d.w.key(NamedKey::Enter);
    assert!(complains(&mut d.w));
    assert_eq!(d.value.get(), "31/2/2026", "left as it was typed");
    d.w.type_in("x");
    assert!(!complains(&mut d.w), "typing again");
    d.w.click(900.0, 700.0);
    assert!(complains(&mut d.w), "and once the field is left");
    let mut d = dated("2026-02-31", DatePickerStyle::new());
    assert!(complains(&mut d.w), "a field that starts with no date");
}

#[test]
fn a_date_typed_in_the_other_form_is_written_in_the_format_once_it_is_entered() {
    let mut d = dated("", DatePickerStyle::new());
    d.w.click(120.0, 48.0);
    d.w.type_in("2026-12-07");
    assert_eq!(d.value.get(), "2026-12-07");
    d.w.key(NamedKey::Enter);
    assert_eq!(d.value.get(), "7/12/2026");
    assert_eq!(d.submitted.get(), vec!["7/12/2026".to_string()]);
    assert!(!complains(&mut d.w));
}

/// Enter, held with `modifiers`.
fn enter_held(w: &mut Window, modifiers: Modifiers) {
    for pressed in [true, false] {
        w.ui.handle_event(WindowEvent::Key(KeyEvent {
            key: Key::Named(NamedKey::Enter),
            text: None,
            modifiers,
            pressed,
            repeat: false,
        }));
    }
    w.sync();
}

/// Ctrl, Alt and the logo key, each held alone.
const SHORTCUTS: [Modifiers; 3] = [
    Modifiers {
        shift: false,
        ctrl: true,
        alt: false,
        logo: false,
    },
    Modifiers {
        shift: false,
        ctrl: false,
        alt: true,
        logo: false,
    },
    Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
        logo: true,
    },
];

#[test]
fn an_enter_held_for_a_shortcut_enters_nothing_in_a_field_of_one_row() {
    // A complaint that waits for what is typed to be entered.
    let value = signal(String::new());
    let mut w = Window::new(move || {
        div().child(outlined_text_field(
            value,
            TextFieldStyle::new()
                .label("Amount")
                .complaint_once_entered(move || {
                    value.with(|t| t.contains(',').then(|| "No commas".to_string()))
                }),
        ))
    });
    w.click(120.0, 48.0);
    w.type_in("1,5");
    for held in SHORTCUTS {
        enter_held(&mut w, held);
        assert!(!texts().contains(&"No commas".to_string()), "{held:?}");
    }
    w.key(NamedKey::Enter);
    assert!(texts().contains(&"No commas".to_string()), "a plain Enter");
    // A date field: neither writes the date in its format nor says it is none.
    let mut d = dated("", DatePickerStyle::new());
    d.w.click(120.0, 48.0);
    d.w.type_in("2026-12-07");
    for held in SHORTCUTS {
        enter_held(&mut d.w, held);
        assert_eq!(d.value.get(), "2026-12-07", "{held:?}");
    }
    d.w.key(NamedKey::Enter);
    assert_eq!(d.value.get(), "7/12/2026", "a plain Enter");
    let mut d = dated("", DatePickerStyle::new());
    d.w.click(120.0, 48.0);
    d.w.type_in("31/2/2026");
    for held in SHORTCUTS {
        enter_held(&mut d.w, held);
        assert!(!complains(&mut d.w), "{held:?}");
    }
    d.w.key(NamedKey::Enter);
    assert!(complains(&mut d.w), "a plain Enter");
}

/// Opens the calendar of a date field with its button, and gives what it shows.
fn open_calendar(d: &mut Dated, button: (f32, f32)) -> Scene {
    d.w.click(button.0, button.1);
    let scene = d.w.settle().expect("the calendar");
    assert_eq!(d.w.popup.as_ref().unwrap().kind, PopupKind::Menu);
    scene
}

/// The day marked as today, in what the calendar shows: the circle with a thin outline.
fn today_mark(scene: &Scene, size: i32) -> RectI {
    all_boxes(scene)
        .into_iter()
        .find(|q| {
            q.border_color == C.primary.snapped() && q.border_widths[0] == 1 && q.rect.width == size
        })
        .expect("today")
        .rect
}

#[test]
fn the_calendar_marks_the_given_today_and_starts_weeks_on_monday_when_asked() {
    // 7/12/2026 is a Monday, and December 2026 starts on a Tuesday: on the second row, in the
    // first column from Monday and in the second from Sunday.
    let today = Date::new(2026, 12, 7);
    for (first, column) in [(1, 0), (0, 1)] {
        let mut d = dated("", DatePickerStyle::new().today(today).first_weekday(first));
        // The button is at the end of the field, 4 from it and 48 wide.
        let scene = open_calendar(&mut d, (20.0 + 280.0 - 4.0 - 24.0, 48.0));
        let g = d.w.popup.as_ref().unwrap().geometry;
        let mark = today_mark(&scene, 40);
        // No title: the row with the month is 56 high, then the days of the week, 48.
        assert_eq!(mark.x - g.x, 12 + column * 48 + 4, "from day {first}");
        assert_eq!(mark.y - g.y, 56 + 48 + 48 + 4, "from day {first}");
    }
    // A today far from the clock's shows its own month.
    let mut d = dated("", DatePickerStyle::new().today(Date::new(2031, 3, 12)));
    let scene = open_calendar(&mut d, (272.0, 48.0));
    let g = d.w.popup.as_ref().unwrap().geometry;
    // March 2031 starts on a Saturday: the 12th is a Wednesday on the third row.
    let mark = today_mark(&scene, 40);
    assert_eq!(
        (mark.x - g.x, mark.y - g.y),
        (12 + 3 * 48 + 4, 56 + 48 + 2 * 48 + 4)
    );
}

#[test]
fn a_day_picked_in_the_calendar_is_written_in_the_format() {
    let today = Date::new(2026, 12, 7);
    let mut d = dated("", DatePickerStyle::new().today(today).first_weekday(1));
    open_calendar(&mut d, (272.0, 48.0));
    let (x, y) = d.w.content();
    // The 8th: the second row, the second column from Monday.
    d.w.click(x + 12.0 + 48.0 + 24.0, y + 56.0 + 48.0 + 48.0 + 24.0);
    assert_eq!(d.value.get(), "8/12/2026");
    d.w.settle();
    assert!(!d.w.open(), "picking closes it");
    // It opens on the date the field holds, and marks it.
    let scene = open_calendar(&mut d, (272.0, 48.0));
    let chosen = all_boxes(&scene)
        .into_iter()
        .find(|q| q.background == C.primary.snapped() && q.rect.width == 40)
        .expect("the 8th");
    let g = d.w.popup.as_ref().unwrap().geometry;
    assert_eq!(chosen.rect.x - g.x, 12 + 48 + 4);
    // Escape closes it without a pick.
    d.w.key(NamedKey::Escape);
    d.w.settle();
    assert!(!d.w.open());
    assert_eq!(d.value.get(), "8/12/2026");
}

#[test]
fn a_compact_calendar_has_smaller_cells() {
    set_density(Density::Compact);
    let today = Date::new(2026, 12, 7);
    let width = signal(0.0f32);
    let mut ui = start_ui(move || {
        div().child(
            date_picker(
                || None,
                |_| {},
                DatePickerStyle::new()
                    .today(today)
                    .first_weekday(1)
                    .no_header(),
            )
            .on_resized(move |w, _| width.set(w)),
        )
    });
    let scene = settle(&mut ui);
    assert_eq!(width.get(), 7.0 * 32.0 + 2.0 * 8.0);
    let mark = today_mark(&scene, 28);
    // The row with the month is 40 high, then the days of the week, 32.
    assert_eq!((mark.x, mark.y), (8 + 2, 40 + 32 + 32 + 2));
}

/// The fruit as `fruit` gives them, with Cherry selected, as what the field holds.
fn cherry_held(typed: &str) -> Vec<Suggestion<usize>> {
    fruit(typed)
        .into_iter()
        .map(|s| {
            let held = *s.value() == 4;
            s.selected(held)
        })
        .collect()
}

/// The row of the selected suggestion in what a list shows: the box in a menu's selected color.
fn selected_row(scene: &Scene) -> Option<RectI> {
    all_boxes(scene)
        .into_iter()
        .find(|q| q.background == C.tertiary_container.snapped())
        .map(|q| q.rect)
}

/// A field to choose a fruit from, whose list opens with the focus on what is selected.
fn opens_on_selected(s: AutocompleteStyle<usize>) -> AutocompleteStyle<usize> {
    s.enter_takes(EnterTakes::First)
        .open_on_focus()
        .open_on_selected()
}

#[test]
fn a_list_can_open_on_what_is_selected_so_that_enter_keeps_it() {
    let mut p = Picker::suggesting(cherry_held, opens_on_selected);
    p.focus();
    let scene = p.w.settle().expect("open with the focus");
    assert_eq!(rows(&scene, 280).len(), 5, "and Cherry");
    let held = selected_row(&scene).expect("Cherry");
    assert_eq!(
        ring(&scene).expect("a row lit").rect.y,
        held.y,
        "Cherry is lit"
    );
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Cherry", "Enter keeps it");
    assert_eq!(p.taken.get(), vec![4]);
    assert!(p.submitted.get().is_empty(), "Enter took the suggestion");
    assert!(!p.w.open());
    // Down and Up go on from it.
    for (k, name, at) in [
        (NamedKey::ArrowDown, "Grape", 5),
        (NamedKey::ArrowUp, "Blackberry", 3),
    ] {
        let mut p = Picker::suggesting(cherry_held, opens_on_selected);
        p.focus();
        p.w.settle();
        p.w.key(k);
        p.w.key(NamedKey::Enter);
        assert_eq!(p.value.get(), name);
        assert_eq!(p.taken.get(), vec![at]);
    }
    // What is typed is searched as before, and Enter takes the first that matches.
    let mut p = Picker::suggesting(cherry_held, opens_on_selected);
    p.focus();
    p.w.type_in("b");
    let scene = p.w.settle().expect("the list");
    assert_eq!(
        ring(&scene).expect("the first lit").rect.y,
        rows(&scene, 280)[0].rect.y
    );
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Banana");
    assert_eq!(p.taken.get(), vec![2]);
    // Closed with Escape while nothing is typed, Down opens it on Cherry again.
    let mut p = Picker::suggesting(cherry_held, opens_on_selected);
    p.focus();
    p.w.settle();
    p.w.key(NamedKey::Escape);
    assert!(!p.w.open());
    p.w.key(NamedKey::ArrowDown);
    let scene = p.w.settle().expect("open again");
    assert_eq!(
        ring(&scene).expect("lit").rect.y,
        selected_row(&scene).unwrap().y
    );
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Cherry");
}

#[test]
fn without_open_on_selected_or_anything_selected_the_first_is_lit() {
    // Without it, the first is lit, Cherry or not.
    let mut p = Picker::suggesting(cherry_held, |s| {
        s.enter_takes(EnterTakes::First).open_on_focus()
    });
    p.focus();
    let scene = p.w.settle().expect("the list");
    assert!(selected_row(&scene).is_some());
    assert_eq!(
        ring(&scene).expect("lit").rect.y,
        rows(&scene, 280)[0].rect.y
    );
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Apple");
    // With it, and nothing selected, the first too.
    let mut p = Picker::new(opens_on_selected);
    p.focus();
    let scene = p.w.settle().expect("the list");
    assert_eq!(
        ring(&scene).expect("lit").rect.y,
        rows(&scene, 280)[0].rect.y
    );
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Apple");
}

#[test]
fn a_list_that_opens_on_what_is_selected_scrolls_to_it() {
    let mut p = Picker::suggesting(
        |_| {
            (0..30)
                .map(|i| suggestion(i, format!("Item {i}")).selected(i == 25))
                .collect()
        },
        |s| opens_on_selected(s).max_rows(4),
    );
    p.focus();
    let scene = p.w.settle().expect("the list");
    let popup = p.w.popup.clone().expect("the list");
    let lit = ring(&scene).expect("Item 25 lit").rect;
    assert_eq!(lit.y, selected_row(&scene).expect("Item 25").y);
    let g = popup.geometry;
    assert!(
        lit.y >= g.y && lit.bottom() <= g.y + popup.wanted.height,
        "{lit:?} in a box {} high at {g:?}",
        popup.wanted.height,
    );
    p.w.key(NamedKey::Enter);
    assert_eq!(p.value.get(), "Item 25");
}

/// Every fruit, whatever is typed, with fruit `held` selected.
fn all_fruit(held: usize) -> Vec<Suggestion<usize>> {
    FRUIT
        .iter()
        .enumerate()
        .map(|(i, name)| suggestion(i, *name).selected(i == held))
        .collect()
}

/// A window with a field to choose a fruit from, as `opens_on_selected` makes, which lists every
/// fruit and selects the one taken last, Cherry until one is; and 200 to its right something to
/// press, 100 by 40. With what the field holds and what it took.
fn held_fruit() -> (Window, Signal<String>, Signal<Vec<usize>>) {
    let value = signal(String::new());
    let taken = signal(Vec::<usize>::new());
    let w = Window::new(move || {
        let held = move || taken.with(|t| t.last().copied().unwrap_or(4));
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(200.0_f32)
            .child(autocomplete_field(
                value,
                move || all_fruit(held()),
                opens_on_selected(
                    AutocompleteStyle::new().on_take(move |i| taken.update(|t| t.push(*i))),
                ),
            ))
            .child(div().w(100.0_f32).h(40.0_f32).focusable())
    });
    (w, value, taken)
}

/// Whether the row the keys are on in the list is the selected one.
fn lit_is_selected(w: &mut Window) -> bool {
    let scene = w.settle().expect("the list");
    ring(&scene).expect("a row lit").rect.y == selected_row(&scene).expect("one selected").y
}

/// Whether the row the keys are on in the list is its first.
fn lit_is_first(w: &mut Window) -> bool {
    let scene = w.settle().expect("the list");
    ring(&scene).expect("a row lit").rect.y == rows(&scene, 280)[0].rect.y
}

#[test]
fn after_a_take_the_list_opens_on_what_is_selected_again() {
    let (mut w, value, taken) = held_fruit();
    w.click(120.0, 48.0);
    assert!(lit_is_selected(&mut w), "Cherry, with the focus");
    // Typed, the first is lit; Down goes on to Apricot, and Enter takes it.
    w.type_in("x");
    assert!(lit_is_first(&mut w));
    w.key(NamedKey::ArrowDown);
    w.key(NamedKey::Enter);
    assert_eq!((value.get(), taken.get()), ("Apricot".to_string(), vec![1]));
    // Down opens the list again on Apricot, which Enter keeps.
    w.key(NamedKey::ArrowDown);
    assert!(
        lit_is_selected(&mut w),
        "Down after a take opens on what it took"
    );
    w.key(NamedKey::Enter);
    assert_eq!(
        (value.get(), taken.get()),
        ("Apricot".to_string(), vec![1, 1])
    );
    // Down goes on from it, to Banana; then a press on the field opens the list on Banana.
    w.key(NamedKey::ArrowDown);
    w.key(NamedKey::ArrowDown);
    w.key(NamedKey::Enter);
    assert_eq!(taken.get(), vec![1, 1, 2]);
    w.click(120.0, 48.0);
    assert!(
        lit_is_selected(&mut w),
        "a press after a take opens on what it took"
    );
    w.key(NamedKey::Enter);
    assert_eq!(
        (value.get(), taken.get()),
        ("Banana".to_string(), vec![1, 1, 2, 2])
    );
    // Something typed after it lights the first, as before.
    w.type_in("a");
    assert!(lit_is_first(&mut w), "typed after a take");
    // Left and come back to, what the field holds is not typed.
    w.key(NamedKey::Escape);
    w.click(550.0, 40.0);
    assert!(!w.open());
    w.click(120.0, 48.0);
    assert_eq!(value.get(), "Bananaa");
    assert!(
        lit_is_selected(&mut w),
        "nothing is typed since the focus came back"
    );
    w.key(NamedKey::Enter);
    assert_eq!(taken.get(), vec![1, 1, 2, 2, 2]);
}

#[test]
fn spaces_alone_are_not_typed_for_a_list_that_opens_on_what_is_selected() {
    let (mut w, value, taken) = held_fruit();
    w.click(120.0, 48.0);
    w.type_in(" ");
    assert!(lit_is_selected(&mut w), "Cherry, with a space typed");
    w.type_in("  ");
    assert!(lit_is_selected(&mut w), "and with three");
    w.key(NamedKey::Enter);
    assert_eq!((value.get(), taken.get()), ("Cherry".to_string(), vec![4]));
}

/// What a field of thousands says while a group after a comma is not three digits long.
const GROUPS: &str = "A comma separates thousands";

fn groups_wrong(text: &str) -> Option<String> {
    text.split(',')
        .skip(1)
        .any(|g| g.len() != 3)
        .then(|| GROUPS.to_string())
}

#[test]
fn a_complaint_can_wait_until_what_is_typed_is_entered() {
    let value = signal(String::new());
    let mut w = Window::new(move || {
        div().child(outlined_text_field(
            value,
            TextFieldStyle::new()
                .label("Amount")
                .complaint_once_entered(move || value.with(|t| groups_wrong(t))),
        ))
    });
    let says = || texts().contains(&GROUPS.to_string());
    w.click(120.0, 48.0);
    w.type_in("1,2");
    assert!(!complains(&mut w), "not while typing");
    assert!(!says());
    w.key(NamedKey::Enter);
    assert!(complains(&mut w), "once Enter is pressed");
    assert!(says());
    w.type_in("3");
    assert!(!complains(&mut w), "typing puts it away");
    assert!(!says());
    w.click(900.0, 700.0);
    assert!(complains(&mut w), "and once the field is left");
    assert!(says());
    w.click(120.0, 48.0);
    assert!(complains(&mut w), "coming back is not typing");
    w.type_in("4");
    assert!(!complains(&mut w));
    w.key(NamedKey::Enter);
    assert!(!complains(&mut w), "1,234 is right");
    assert!(!says());
    // A field that holds something wrong before anything is typed says so at once.
    let held = signal("1,5".to_string());
    let mut w = Window::new(move || {
        div().child(outlined_text_field(
            held,
            TextFieldStyle::new().complaint_once_entered(move || held.with(|t| groups_wrong(t))),
        ))
    });
    assert!(complains(&mut w));
    // A complaint that does not wait says so while typing, as before.
    let plain = signal(String::new());
    let mut w = Window::new(move || {
        div().child(outlined_text_field(
            plain,
            TextFieldStyle::new().complaint(move || plain.with(|t| groups_wrong(t))),
        ))
    });
    w.click(120.0, 48.0);
    w.type_in("1,2");
    assert!(complains(&mut w));
}

#[test]
fn a_press_outside_of_the_list_only_closes_it() {
    let value = signal(String::new());
    let focus = signal(Vec::<bool>::new());
    let (pressed, hovered, wheeled) = (signal(0), signal(false), signal(0));
    // The field, and 200 to its right something to press, 100 by 40.
    let mut w = Window::new(move || {
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(200.0_f32)
            .child(autocomplete_field(
                value,
                move || value.with(|typed| fruit(typed)),
                AutocompleteStyle::new().field(
                    TextFieldStyle::new().on_focus_change(move |on| focus.update(|f| f.push(on))),
                ),
            ))
            .child(
                div()
                    .w(100.0_f32)
                    .h(40.0_f32)
                    .focusable()
                    .on_click(move |_| pressed.update(|n| *n += 1))
                    .on_hover(move |on| hovered.set(on))
                    .on_scroll(move |_| wheeled.update(|n| *n += 1)),
            )
    });
    w.click(120.0, 48.0);
    w.type_in("ap");
    assert!(w.open());
    // The pointer's hover and wheel reach the rest of the window, and leave the list open.
    pointer_at(&mut w.ui, 550.0, 40.0);
    assert!(hovered.get());
    w.ui.handle_event(WindowEvent::Scroll {
        position: PointF::new(550.0, 40.0),
        delta_x: 0.0,
        delta_y: 1.0,
        modifiers: Modifiers::default(),
        source: ScrollSource::Wheel,
        phase: ScrollPhase::Single,
        time: 0,
    });
    w.sync();
    assert_eq!(wheeled.get(), 1);
    assert!(w.open());
    // A press there closes the list and does nothing else: the field keeps the keyboard.
    w.click(550.0, 40.0);
    assert!(!w.open());
    assert_eq!(pressed.get(), 0, "the press reached nothing");
    assert_eq!(focus.get(), vec![true]);
    w.type_in("r");
    assert_eq!(value.get(), "apr", "the keys are the field's");
    assert!(w.open(), "typing opens it again");
    w.click(550.0, 40.0);
    assert!(!w.open());
    assert_eq!(pressed.get(), 0);
    // With the list closed, a press is a press.
    w.click(550.0, 40.0);
    assert_eq!(pressed.get(), 1);
    assert_eq!(focus.get(), vec![true, false]);

    // A press on the field leaves the list open, and reaches the field: before the "a" here.
    let mut p = Picker::new(|s| s);
    p.focus();
    p.w.type_in("ap");
    assert!(p.w.open());
    p.w.click(37.0, 48.0);
    assert!(p.w.open(), "a press on the field keeps it open");
    p.w.type_in("x");
    assert_eq!(p.value.get(), "xap");
}

/// A field of fruit with `on_close`, and how often it was called, and how often the box beside the
/// field was pressed.
struct Closing {
    w: Window,
    value: Signal<String>,
    taken: Signal<Vec<usize>>,
    closed: Signal<usize>,
    pressed: Signal<usize>,
}

/// A window as `held_fruit` makes, whose field suggests what `suggest` gives for what it holds and
/// the fruit taken last (Cherry until one is), as `style` has it, and counts the calls of its
/// `on_close`; and whose box, 200 to its right, counts its presses.
fn closing(
    suggest: fn(&str, usize) -> Vec<Suggestion<usize>>,
    style: impl FnOnce(AutocompleteStyle<usize>) -> AutocompleteStyle<usize> + 'static,
) -> Closing {
    let value = signal(String::new());
    let taken = signal(Vec::<usize>::new());
    let (closed, pressed) = (signal(0), signal(0));
    let w = Window::new(move || {
        let held = move || taken.with(|t| t.last().copied().unwrap_or(4));
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(200.0_f32)
            .child(autocomplete_field(
                value,
                move || value.with(|typed| suggest(typed, held())),
                style(
                    AutocompleteStyle::new()
                        .on_take(move |i| taken.update(|t| t.push(*i)))
                        .on_close(move || closed.update(|n| *n += 1)),
                ),
            ))
            .child(
                div()
                    .w(100.0_f32)
                    .h(40.0_f32)
                    .focusable()
                    .on_click(move |_| pressed.update(|n| *n += 1)),
            )
    });
    Closing {
        w,
        value,
        taken,
        closed,
        pressed,
    }
}

#[test]
fn a_list_closed_with_nothing_taken_says_so() {
    let mut c = closing(|_, held| all_fruit(held), opens_on_selected);
    // A press outside of the list and of the field: a call, and the press does nothing else.
    c.w.click(120.0, 48.0);
    assert!(c.w.open(), "open with the focus");
    assert_eq!(c.closed.get(), 0);
    c.w.click(550.0, 40.0);
    assert!(!c.w.open());
    assert_eq!((c.closed.get(), c.pressed.get()), (1, 0));
    // Escape: a call, and the text stays what was typed: what the field shows then is the app's.
    c.w.type_in("x");
    assert!(c.w.open());
    c.w.key(NamedKey::Escape);
    assert!(!c.w.open());
    assert_eq!((c.closed.get(), c.value.get()), (2, "x".to_string()));
    // With the list closed, Escape and Enter close nothing, and are no call.
    c.w.key(NamedKey::Escape);
    c.w.key(NamedKey::Enter);
    assert_eq!(c.closed.get(), 2);
    // A press on the field leaves the list open: no call.
    c.w.key(NamedKey::ArrowDown);
    assert!(c.w.open());
    c.w.click(37.0, 48.0);
    assert!(c.w.open(), "a press on the field keeps it open");
    assert_eq!(c.closed.get(), 2);
    // A take closes it and is no call, by Enter or by a click.
    c.w.key(NamedKey::Enter);
    assert!(!c.w.open());
    assert_eq!(c.taken.get(), vec![4]);
    c.w.click(120.0, 48.0);
    c.w.settle();
    let (x, y) = {
        let (x, y) = c.w.content();
        (x + 30.0, y + 2.0 + 2.0 * 46.0 + 22.0)
    };
    c.w.click(x, y);
    assert_eq!(c.taken.get(), vec![4, 2], "Banana, by a click");
    assert!(!c.w.open());
    assert_eq!(c.closed.get(), 2);
    // The platform closing it: a call.
    c.w.key(NamedKey::ArrowDown);
    let id = c.w.popup.as_ref().expect("the list").id;
    c.w.ui.handle_event(WindowEvent::PopupDismissed(id));
    assert!(!c.w.open());
    assert_eq!(c.closed.get(), 3);
    // The field losing the focus is no call: with the list closed, to a press on the box, which
    // that press reaches; and with the list open, to Tab.
    c.w.click(550.0, 40.0);
    assert_eq!((c.closed.get(), c.pressed.get()), (3, 1));
    c.w.click(120.0, 48.0);
    assert!(c.w.open());
    c.w.key(NamedKey::Tab);
    assert!(!c.w.open());
    c.w.type_in("q");
    assert!(!c.value.get().ends_with('q'), "the keys went on");
    assert_eq!(c.closed.get(), 3);

    // An Enter that takes nothing, in a field whose text is what counts: a call.
    let mut c = closing(|typed, _| fruit(typed), |s| s);
    c.w.click(120.0, 48.0);
    c.w.type_in("ap");
    assert!(c.w.open());
    c.w.key(NamedKey::Enter);
    assert!(!c.w.open());
    assert_eq!((c.closed.get(), c.value.get()), (1, "ap".to_string()));
    // A list that only hides, with nothing to suggest, is no call; nor is Escape then, which
    // closes nothing.
    c.w.type_in("zz");
    assert!(!c.w.open());
    c.w.key(NamedKey::Escape);
    assert_eq!(c.closed.get(), 1);
}

#[test]
fn after_a_close_with_nothing_taken_the_list_opens_on_what_is_selected() {
    // With `on_close`, nothing is typed after the call: "x" typed lights the first, and once the
    // list is closed by Escape, Down opens it on Cherry, which Enter keeps.
    let mut c = closing(|_, held| all_fruit(held), opens_on_selected);
    c.w.click(120.0, 48.0);
    c.w.type_in("x");
    assert!(lit_is_first(&mut c.w));
    c.w.key(NamedKey::Escape);
    c.w.key(NamedKey::ArrowDown);
    assert!(lit_is_selected(&mut c.w), "after Escape");
    c.w.key(NamedKey::Enter);
    assert_eq!(c.taken.get(), vec![4]);
    // The same after a press outside, and with a press on the field.
    c.w.type_in("x");
    assert!(lit_is_first(&mut c.w));
    c.w.click(550.0, 40.0);
    assert!(!c.w.open());
    c.w.click(120.0, 48.0);
    assert!(lit_is_selected(&mut c.w), "after a press outside");
    c.w.key(NamedKey::Enter);
    assert_eq!(c.taken.get(), vec![4, 4]);
    // Without it, as before: what was typed still counts, and Down opens the list on the first.
    let (mut w, _, _) = held_fruit();
    w.click(120.0, 48.0);
    w.type_in("x");
    w.key(NamedKey::Escape);
    w.key(NamedKey::ArrowDown);
    assert!(lit_is_first(&mut w), "without on_close");
}
