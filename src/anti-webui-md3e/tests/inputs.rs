//! Text fields, search, menus, FAB menus, split buttons and pickers. See
//! `docs/design/20-md3e-components.md`.

mod common;

use anti_webui::core::event::{NamedKey, WindowEvent};
use anti_webui::core::geometry::PointI;
use anti_webui::core::platform::{PlatformRequest, PopupParams};
use anti_webui::prelude::*;
use anti_webui_md3e::components::{
    ButtonKind, Date, DatePickerStyle, MenuItem, MenuStyle, SearchStyle, SplitButtonStyle,
    TextFieldStyle, TimePickerStyle, date_picker, dropdown_field, fab_menu, fab_menu_item, menu,
    menu_item, outlined_text_field, search_bar, split_button, styled_menu, text_field, time_picker,
    typed_dropdown_field,
};
use anti_webui_md3e::icons;
use common::*;

/// The tallest glyphs of a color are in the text that has it: where they stand and how big they are.
fn label_of(scene: &anti_webui::core::scene::Scene, color: Color) -> (f32, f32) {
    let run = glyphs(scene)
        .into_iter()
        .find(|g| g.color == color.snapped())
        .expect("the label");
    (run.glyphs[0].y, run.size)
}

#[test]
fn the_label_of_a_field_floats_when_it_gets_the_focus() {
    let value = signal(String::new());
    let mut ui =
        start_ui(move || div().child(text_field(value, TextFieldStyle::new().label("Name"))));
    let scene = settle(&mut ui);
    let (y_rest, size_rest) = label_of(&scene, C.on_surface_variant);
    assert_eq!(size_rest, 16.0);
    let line = colored(&scene, C.on_surface_variant)
        .pop()
        .expect("the line");
    assert_eq!(
        (line.rect.width, line.rect.height, line.rect.bottom()),
        (280, 1, 56)
    );
    assert_eq!(
        colored(&scene, C.surface_container_highest)
            .pop()
            .unwrap()
            .radii,
        [4.0, 4.0, 0.0, 0.0]
    );

    click(&mut ui, 100.0, 28.0);
    let scene = settle(&mut ui);
    let (y_up, size_up) = label_of(&scene, C.primary);
    assert_eq!(size_up, 12.0);
    assert!(y_up < y_rest, "{y_up} {y_rest}");
    let line = colored(&scene, C.primary).pop().expect("the line");
    assert_eq!(line.rect.height, 2, "thicker with the focus");
}

#[test]
fn a_field_with_text_keeps_its_label_up_without_the_focus() {
    let value = signal("Text".to_string());
    let mut ui =
        start_ui(move || div().child(text_field(value, TextFieldStyle::new().label("Name"))));
    let scene = settle(&mut ui);
    assert_eq!(label_of(&scene, C.on_surface_variant).1, 12.0);
    value.set(String::new());
    let scene = settle(&mut ui);
    assert_eq!(label_of(&scene, C.on_surface_variant).1, 16.0);
}

#[test]
fn a_field_in_error_says_so() {
    let value = signal(String::new());
    let mut ui = start_ui(move || {
        div().child(text_field(
            value,
            TextFieldStyle::new()
                .label("Name")
                .error_when(|| true)
                .supporting(|| "Wrong".to_string()),
        ))
    });
    let scene = settle(&mut ui);
    assert_eq!(
        colored(&scene, C.error)
            .pop()
            .expect("the line")
            .rect
            .height,
        1
    );
    let errors = glyphs(&scene)
        .into_iter()
        .filter(|g| g.color == C.error.snapped())
        .count();
    assert_eq!(errors, 2, "the label and the line below");
}

#[test]
fn typing_goes_to_the_value() {
    let value = signal(String::new());
    let mut ui = start_ui(move || {
        div().child(outlined_text_field(
            value,
            TextFieldStyle::new().label("Name"),
        ))
    });
    click(&mut ui, 100.0, 28.0);
    ui.handle_event(WindowEvent::Key(anti_webui::core::event::KeyEvent {
        key: Key::Character("a".to_string()),
        text: Some("a".to_string()),
        modifiers: Default::default(),
        pressed: true,
        repeat: false,
    }));
    ui.update();
    assert_eq!(value.get(), "a");
}

#[test]
fn an_outlined_field_draws_its_outline_with_a_shader_and_has_no_background() {
    let value = signal(String::new());
    let mut ui = start_ui(move || {
        div().child(outlined_text_field(
            value,
            TextFieldStyle::new().label("Name"),
        ))
    });
    let scene = settle(&mut ui);
    let outline = shaders(&scene).pop().expect("the outline");
    assert_eq!((outline.rect.width, outline.rect.height), (280, 56));
    assert!(colored(&scene, C.surface_container_highest).is_empty());
}

#[test]
fn a_dropdown_chooses_with_a_menu() {
    let value = signal("One".to_string());
    let mut ui = start_ui(move || {
        div().child(dropdown_field(
            value,
            vec!["One".to_string(), "Two".to_string()],
            TextFieldStyle::new().label("Number"),
            false,
        ))
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    let shown = popups_shown(&mut ui);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].kind, PopupKind::Menu);
}

fn open_menu(ui: &mut anti_webui::core::Ui) -> anti_webui::core::platform::PopupParams {
    let shown = popups_shown(ui);
    let p = shown.first().cloned().expect("the menu");
    ui.handle_event(WindowEvent::PopupConfigured {
        id: p.id,
        origin: PointI::new(0, 100),
        size: p.wanted,
    });
    ui.update();
    p
}

#[test]
fn a_menu_opens_runs_what_is_chosen_and_closes() {
    let open = signal(false);
    let done = signal(0);
    let mut ui = start_ui(move || {
        div().w(100.0).h(40.0).child(menu(
            move || open.get(),
            move || open.set(false),
            vec![vec![
                menu_item("One").on_click(move || {
                    done.update(|d| *d += 1);
                    open.set(false);
                }),
                menu_item("Two"),
            ]],
        ))
    });
    settle(&mut ui);
    open.set(true);
    let params = open_menu(&mut ui);
    assert!(params.wanted.width >= 112);
    let frame = ui.paint_frame(std::time::Instant::now());
    assert_eq!(frame.popups.len(), 1);
    settle(&mut ui);
    // The first item is 2 from the top of the group, 44 high.
    let top = 100.0 + params.geometry.y as f32;
    click(&mut ui, params.geometry.x as f32 + 30.0, top + 24.0);
    assert_eq!(done.get(), 1);
    assert!(!open.get());
    let closing = |r: &anti_webui::core::platform::PlatformRequest| {
        matches!(
            r,
            anti_webui::core::platform::PlatformRequest::ClosePopup(_)
        )
    };
    assert!(
        !ui.take_requests().iter().any(closing),
        "not before it faded"
    );
    settle(&mut ui);
    let closes = ui.take_requests();
    assert!(
        closes.iter().any(|r| matches!(
            r,
            anti_webui::core::platform::PlatformRequest::ClosePopup(_)
        )),
        "it goes after fading"
    );
}

#[test]
fn a_menu_can_open_again_after_a_press_outside() {
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().size_full().child(div().w(100.0).h(40.0).child(menu(
            move || open.get(),
            move || open.set(false),
            vec![vec![menu_item("One")]],
        )))
    });
    settle(&mut ui);
    open.set(true);
    open_menu(&mut ui);
    settle(&mut ui);
    click(&mut ui, 900.0, 700.0);
    assert!(!open.get());
    // Right away, while it would still be fading.
    open.set(true);
    assert_eq!(popups_shown(&mut ui).len(), 1, "built again");
}

#[test]
fn escape_closes_a_menu() {
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().w(100.0).h(40.0).child(menu(
            move || open.get(),
            move || open.set(false),
            vec![vec![menu_item("One")]],
        ))
    });
    settle(&mut ui);
    open.set(true);
    open_menu(&mut ui);
    key(&mut ui, NamedKey::Escape);
    assert!(!open.get());
}

#[test]
fn a_menu_can_hang_from_a_point() {
    // A box of 100 by 40 at 20, 30, which the menu is a child of; the point is elsewhere.
    let at = signal(None::<anti_webui::core::geometry::RectI>);
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().size_full().pl(20.0_f32).pt(30.0_f32).child(
            div().w(100.0).h(40.0).child(styled_menu(
                move || open.get(),
                move || open.set(false),
                vec![vec![menu_item("One")]],
                MenuStyle::new().at(at),
            )),
        )
    });
    settle(&mut ui);
    let point = anti_webui::core::geometry::RectI::new(240, 180, 1, 1);
    at.set(Some(point));
    open.set(true);
    let shown = popups_shown(&mut ui);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].anchor, point);
    // Without it, it hangs from the box.
    let mut ui = start_ui(move || {
        div().size_full().pl(20.0_f32).pt(30.0_f32).child(
            div().w(100.0).h(40.0).child(styled_menu(
                || true,
                || {},
                vec![vec![menu_item("One")]],
                MenuStyle::new(),
            )),
        )
    });
    let shown = popups_shown(&mut ui);
    assert_eq!(
        shown[0].anchor,
        anti_webui::core::geometry::RectI::new(20, 30, 100, 40)
    );
}

#[test]
fn a_fab_menu_opens_from_the_item_closest_to_it() {
    let open = signal(false);
    let chosen = signal(0);
    let mut ui = start_ui(move || {
        div().p(300.0).child(fab_menu(
            icons::ADD,
            move || open.get(),
            move || open.update(|o| *o = !*o),
            vec![
                fab_menu_item(icons::IMAGE, "Far", || {}),
                fab_menu_item(icons::VIDEOCAM, "Near", move || chosen.set(1)),
            ],
        ))
    });
    let toggle = |scene: &anti_webui::core::scene::Scene| {
        boxes(scene)
            .into_iter()
            .find(|q| q.rect.height == 56 && q.rect.width == 56)
    };
    let scene = settle(&mut ui);
    let button = toggle(&scene).expect("the button");
    assert_eq!(button.radii, [16.0; 4]);
    assert_eq!(button.background, C.primary_container.snapped());
    click(&mut ui, 328.0, 328.0);
    assert!(open.get());
    let mut order = Vec::new();
    watch(&mut ui, 500, |scene| {
        let wide: Vec<_> = all_boxes(scene)
            .into_iter()
            .filter(|q| q.rect.y < 300 && q.rect.width > 0 && q.rect.height == 56)
            .map(|q| q.rect.y)
            .collect();
        if order.last() != Some(&wide) {
            order.push(wide);
        }
    });
    let first_shown = order.iter().find(|w| !w.is_empty()).expect("items");
    assert_eq!(first_shown.len(), 1, "one at a time: {order:?}");
    assert!(first_shown[0] > 200, "the closest first: {order:?}");
    let scene = settle(&mut ui);
    let button = toggle(&scene).expect("the button");
    assert_eq!(button.radii, [28.0; 4]);
    assert_eq!(button.background, C.primary.snapped());
    assert_at_rest(&mut ui);
}

#[test]
fn clicking_an_item_of_a_fab_menu_does_not_toggle_it() {
    let open = signal(true);
    let chosen = signal(0);
    let mut ui = start_ui(move || {
        div().p(300.0).child(fab_menu(
            icons::ADD,
            move || open.get(),
            move || open.update(|o| *o = !*o),
            vec![fab_menu_item(icons::IMAGE, "Item", move || chosen.set(1))],
        ))
    });
    let scene = settle(&mut ui);
    let item = colored(&scene, C.primary_container)
        .pop()
        .expect("the item");
    click(
        &mut ui,
        (item.rect.right() - 20) as f32,
        (item.rect.y + 28) as f32,
    );
    assert_eq!(chosen.get(), 1);
    assert!(open.get());
}

#[test]
fn the_parts_of_a_split_button_do_different_things() {
    let main = signal(0);
    let more = signal(0);
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().flex().child(split_button(
            "Send",
            move || open.get(),
            move || main.update(|m| *m += 1),
            move || more.update(|m| *m += 1),
            SplitButtonStyle::new(ButtonKind::Filled),
        ))
    });
    let scene = settle(&mut ui);
    let parts = colored(&scene, C.primary);
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[1].rect.x - parts[0].rect.right(), 2);
    assert_eq!(parts[0].radii, [20.0, 4.0, 4.0, 20.0]);
    assert_eq!(parts[1].radii, [4.0, 20.0, 20.0, 4.0]);
    click(&mut ui, (parts[0].rect.x + 10) as f32, 20.0);
    assert_eq!((main.get(), more.get()), (1, 0));
    click(&mut ui, (parts[1].rect.x + 10) as f32, 20.0);
    assert_eq!((main.get(), more.get()), (1, 1));
    open.set(true);
    let scene = settle(&mut ui);
    let trailing = colored(&scene, C.primary).pop().unwrap();
    let full = trailing.rect.width.min(trailing.rect.height) as f32 / 2.0;
    assert!(
        trailing.radii[0] >= full,
        "round while open: {:?}",
        trailing.radii
    );
}

#[test]
fn a_search_bar_opens_over_the_page_in_place_and_goes_back() {
    let value = signal(String::new());
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().p(50.0).child(search_bar(
            value,
            move || open.get(),
            move |v| open.set(v),
            || div().h(300.0),
            SearchStyle::new().placeholder("Search").width(360.0),
        ))
    });
    let scene = settle(&mut ui);
    let pill = colored(&scene, C.surface_container_high)
        .pop()
        .expect("the bar");
    assert_eq!((pill.rect.x, pill.rect.y, pill.rect.height), (50, 50, 56));
    click(&mut ui, 200.0, 78.0);
    assert!(open.get());
    let scene = settle(&mut ui);
    let panel = colored(&scene, C.surface_container_high)
        .pop()
        .expect("the panel");
    assert_eq!(
        (panel.rect.x, panel.rect.y, panel.rect.width),
        (50, 50, 360)
    );
    assert_eq!(panel.rect.height, 56 + 1 + 300);
    // The focus is in its field.
    ui.handle_event(WindowEvent::Key(anti_webui::core::event::KeyEvent {
        key: Key::Character("x".to_string()),
        text: Some("x".to_string()),
        modifiers: Default::default(),
        pressed: true,
        repeat: false,
    }));
    ui.update();
    assert_eq!(value.get(), "x");
    key(&mut ui, NamedKey::Escape);
    assert!(!open.get());
    let scene = settle(&mut ui);
    let pill = colored(&scene, C.surface_container_high);
    assert_eq!(pill.len(), 1, "only the bar is left");
    assert_at_rest(&mut ui);
}

#[test]
fn a_full_screen_search_covers_the_window() {
    let value = signal(String::new());
    let open = signal(true);
    let mut ui = start_ui(move || {
        div().p(50.0).child(search_bar(
            value,
            move || open.get(),
            move |v| open.set(v),
            || div().h(300.0),
            SearchStyle::new().width(360.0).full_screen(),
        ))
    });
    let scene = settle(&mut ui);
    let panel = colored(&scene, C.surface_container_low)
        .pop()
        .expect("the panel");
    assert_eq!(
        (
            panel.rect.x,
            panel.rect.y,
            panel.rect.width,
            panel.rect.height
        ),
        (0, 0, 1000, 800)
    );
    assert_eq!(panel.radii, [0.0; 4]);
}

#[test]
fn dates_are_counted_right() {
    assert_eq!(Date::new(2026, 11, 4).weekday(), 3);
    assert_eq!(Date::new(2000, 1, 1).weekday(), 6);
    assert_eq!(Date::new(1970, 1, 1).weekday(), 4);
    assert_eq!(Date::new(2024, 2, 29).weekday(), 4);
}

#[test]
fn a_date_picker_chooses_a_day_and_moves_between_months() {
    let date = signal(Some(Date::new(2024, 2, 10)));
    let mut ui = start_ui(move || {
        div().child(date_picker(
            move || date.get(),
            move |d| date.set(Some(d)),
            DatePickerStyle::new(),
        ))
    });
    let scene = settle(&mut ui);
    let chosen = colored(&scene, C.primary).pop().expect("the selected day");
    assert_eq!((chosen.rect.width, chosen.rect.height), (40, 40));
    // February 2024 starts on a Thursday, and the 10th is a Saturday in the second row.
    let (x, y) = (chosen.rect.x + 20, chosen.rect.y + 20);
    assert_eq!(x, 12 + 6 * 48 + 24);
    click(&mut ui, (x - 48) as f32, y as f32);
    assert_eq!(date.get(), Some(Date::new(2024, 2, 9)));
    let scene = settle(&mut ui);
    let chosen = colored(&scene, C.primary).pop().expect("the selected day");
    assert_eq!(chosen.rect.x + 20, x - 48);
    // The arrow to the next month is on the right of its row.
    let row_y = 120 + 1 + 28;
    click(&mut ui, 360.0 - 12.0 - 20.0, row_y as f32);
    let mut moving = 0;
    watch(&mut ui, 300, |scene| {
        moving = moving.max(glyphs(scene).len());
    });
    assert_at_rest(&mut ui);
    let scene = settle(&mut ui);
    assert!(colored(&scene, C.primary).is_empty(), "another month");
    assert!(moving > glyphs(&scene).len(), "both months on the way");
}

#[test]
fn a_date_picker_without_a_header_starts_with_the_month() {
    let date = Some(Date::new(2024, 2, 10));
    let with = settle(&mut start_ui(move || {
        div().child(date_picker(move || date, |_| {}, DatePickerStyle::new()))
    }));
    let without = settle(&mut start_ui(move || {
        div().child(date_picker(
            move || date,
            |_| {},
            DatePickerStyle::new().no_header(),
        ))
    }));
    let day = |scene| {
        colored(scene, C.primary)
            .pop()
            .expect("the selected day")
            .rect
    };
    // The title, the date and the line under them are 121 high.
    assert_eq!(day(&with).y - day(&without).y, 121);
}

#[test]
fn a_time_picker_turns_its_hand_and_goes_on_to_the_minutes() {
    let time = signal((9u32, 41u32));
    let mut ui = start_ui(move || {
        div().flex().child(time_picker(
            move || time.get(),
            move |t| time.set(t),
            TimePickerStyle::new().twenty_four_hours(),
        ))
    });
    settle(&mut ui);
    // The dial is 256, 80 + 36 from the top, in the middle of the picker.
    let dial = (112.0 + 12.0, 116.0 + 128.0);
    let center_x = 216.0 / 2.0;
    let _ = dial;
    let (cx, cy) = (center_x, 116.0 + 128.0);
    // 3 o'clock on the outside.
    click(&mut ui, cx + 101.0, cy);
    assert_eq!(time.get().0, 3);
    // Now it goes on to the minutes, after a moment.
    wait(&mut ui, 500);
    settle(&mut ui);
    click(&mut ui, cx, cy + 101.0);
    assert_eq!(time.get(), (3, 30));
    assert_at_rest(&mut ui);
}

#[test]
fn a_time_picker_has_am_and_pm_unless_it_counts_to_24() {
    let time = signal((9u32, 0u32));
    let mut ui = start_ui(move || {
        div().flex().child(time_picker(
            move || time.get(),
            move |t| time.set(t),
            TimePickerStyle::new(),
        ))
    });
    let scene = settle(&mut ui);
    // AM is selected: 96 + 24 + 96 + 12 from the left.
    let selected = colored(&scene, C.primary_container);
    assert_eq!(selected.len(), 2, "the hour and AM");
    click(&mut ui, 96.0 + 24.0 + 96.0 + 12.0 + 26.0, 60.0);
    assert_eq!(time.get(), (21, 0));
}

#[test]
fn the_items_of_a_fab_menu_open_to_the_width_of_their_labels() {
    let open = signal(false);
    let closing = signal(0);
    let mut ui = start_ui(move || {
        div().p(300.0).child(fab_menu(
            icons::ADD,
            move || open.get(),
            || {},
            vec![fab_menu_item(
                icons::IMAGE,
                "A label with several words",
                move || closing.set(1),
            )],
        ))
    });
    settle(&mut ui);
    open.set(true);
    let mut widths = Vec::new();
    watch(&mut ui, 800, |scene| {
        widths.extend(
            all_boxes(scene)
                .iter()
                .filter(|q| q.rect.y < 300 && q.rect.height == 56)
                .map(|q| q.rect.width),
        );
    });
    let full = *widths.last().expect("the item");
    assert!(full > 150, "all of the label on one line: {full}");
    let step = widths
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .max()
        .unwrap();
    assert!(step < full / 3, "in one movement: {widths:?}");
}

#[test]
fn the_keys_go_through_a_menu_past_what_is_disabled_and_choosing_closes_it() {
    let open = signal(false);
    let chosen = signal("");
    let mut ui = start_ui(move || {
        div().w(100.0).h(40.0).child(menu(
            move || open.get(),
            move || open.set(false),
            vec![vec![
                menu_item("One").on_click(move || chosen.set("one")),
                menu_item("Off")
                    .disabled_when(|| true)
                    .on_click(move || chosen.set("off")),
                menu_item("Three").on_click(move || chosen.set("three")),
            ]],
        ))
    });
    settle(&mut ui);
    open.set(true);
    open_menu(&mut ui);
    settle(&mut ui);
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(chosen.get(), "three", "past what is disabled");
    assert!(!open.get(), "choosing closes it");
}

/// Plays frames until a popup is at rest, and gives what the first popup shows.
fn settled_popup(ui: &mut anti_webui::core::Ui) -> anti_webui::core::scene::Scene {
    let start = std::time::Instant::now();
    let mut frame = None;
    for t in (0..=1500).step_by(8) {
        let now = start + std::time::Duration::from_millis(t);
        ui.animate(now);
        ui.update();
        frame = Some(ui.paint_frame(now));
    }
    let mut popups = frame.expect("a frame").popups;
    assert!(!popups.is_empty(), "a popup");
    popups.remove(0).1
}

/// The platform shows popup `p` with a box of `size`, as a screen with less room than it asks for
/// does.
fn answer(ui: &mut anti_webui::core::Ui, p: &PopupParams, size: anti_webui::core::geometry::SizeI) {
    ui.handle_event(WindowEvent::PopupConfigured {
        id: p.id,
        origin: PointI::new(0, 100),
        size,
    });
    ui.update();
}

/// The box the platform gave popup `p`, `height` high, in what the popup shows.
fn popup_box(p: &PopupParams, height: i32) -> (i32, i32, i32, i32) {
    let g = p.geometry;
    (g.x, g.y, g.right(), g.y + height)
}

fn inside(q: &anti_webui::core::scene::Quad, b: (i32, i32, i32, i32)) -> bool {
    q.rect.x >= b.0 && q.rect.y >= b.1 && q.rect.right() <= b.2 && q.rect.bottom() <= b.3
}

/// A hundred items, of which `chosen` is selected.
fn hundred(chosen: usize) -> Vec<Vec<MenuItem>> {
    vec![
        (0..100)
            .map(|i| menu_item(format!("Item {i}")).selected_when(move || i == chosen))
            .collect(),
    ]
}

#[test]
fn a_menu_with_a_largest_height_scrolls_to_its_chosen_item() {
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().w(100.0).h(40.0).child(styled_menu(
            move || open.get(),
            move || open.set(false),
            hundred(90),
            MenuStyle::new().max_height(200.0).open_on_selected(),
        ))
    });
    settle(&mut ui);
    open.set(true);
    let p = open_menu(&mut ui);
    assert!(p.wanted.height <= 200, "{:?}", p.wanted);
    let scene = settled_popup(&mut ui);
    let chosen = all_boxes(&scene)
        .into_iter()
        .find(|q| q.background == C.tertiary_container.snapped())
        .expect("the chosen item");
    assert!(
        inside(&chosen, popup_box(&p, p.wanted.height)),
        "{:?} in {:?}",
        chosen.rect,
        p.geometry
    );
}

#[test]
fn a_menu_the_screen_shortens_keeps_its_lit_item_in_view() {
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().w(100.0).h(40.0).child(styled_menu(
            move || open.get(),
            move || open.set(false),
            hundred(90),
            MenuStyle::new().max_height(600.0).open_on_selected(),
        ))
    });
    settle(&mut ui);
    open.set(true);
    let shown = popups_shown(&mut ui);
    let p = shown.first().cloned().expect("the menu");
    assert_eq!(p.wanted.height, 600);
    let short = anti_webui::core::geometry::SizeI::new(p.wanted.width, 200);
    answer(&mut ui, &p, short);
    let scene = settled_popup(&mut ui);
    let chosen = all_boxes(&scene)
        .into_iter()
        .find(|q| q.background == C.tertiary_container.snapped())
        .expect("the chosen item");
    assert!(
        inside(&chosen, popup_box(&p, 200)),
        "{:?} in a box 200 high at {:?}",
        chosen.rect,
        p.geometry
    );
}

#[test]
fn the_keys_go_on_from_the_chosen_item() {
    let open = signal(false);
    let chosen = signal("");
    let mut ui = start_ui(move || {
        div().w(100.0).h(40.0).child(styled_menu(
            move || open.get(),
            move || open.set(false),
            vec![vec![
                menu_item("One").on_click(move || chosen.set("one")),
                menu_item("Two")
                    .selected_when(|| true)
                    .on_click(move || chosen.set("two")),
                menu_item("Three").on_click(move || chosen.set("three")),
            ]],
            MenuStyle::new().open_on_selected(),
        ))
    });
    settle(&mut ui);
    open.set(true);
    open_menu(&mut ui);
    settle(&mut ui);
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(chosen.get(), "three", "on from the chosen item");
}

#[test]
fn the_keys_keep_their_item_in_view_with_its_ring_inside_it() {
    let open = signal(false);
    let mut ui = start_ui(move || {
        div().w(100.0).h(40.0).child(styled_menu(
            move || open.get(),
            move || open.set(false),
            hundred(100),
            MenuStyle::new().max_height(200.0),
        ))
    });
    settle(&mut ui);
    open.set(true);
    let p = open_menu(&mut ui);
    settle(&mut ui);
    key(&mut ui, NamedKey::End);
    let scene = settled_popup(&mut ui);
    let ring = all_boxes(&scene)
        .into_iter()
        .find(|q| q.border_color == C.focus_indicator.snapped() && q.border_widths[0] > 0)
        .expect("the ring of the last item");
    // Items are 4 in from the sides of the group, which is as wide as the box.
    assert_eq!(ring.rect.x, p.geometry.x + 4, "inside the item");
    assert_eq!(ring.rect.width, p.geometry.width - 8, "inside the item");
    assert!(
        inside(&ring, popup_box(&p, p.wanted.height)),
        "{:?} in {:?}",
        ring.rect,
        p.geometry
    );
}

#[test]
fn a_menu_as_wide_as_a_wide_anchor_has_items_as_wide() {
    for (anchor_width, item_width) in [(400.0, 392), (280.0, 272)] {
        let open = signal(false);
        let anchor = node_ref();
        let mut ui = start_ui(move || {
            div()
                .child(div().w(anchor_width).h(40.0).node_ref(anchor))
                .child(styled_menu(
                    move || open.get(),
                    move || open.set(false),
                    vec![vec![menu_item("A").selected_when(|| true), menu_item("B")]],
                    MenuStyle::new().anchor(anchor).match_anchor_width(),
                ))
        });
        settle(&mut ui);
        open.set(true);
        open_menu(&mut ui);
        let scene = settled_popup(&mut ui);
        let item = all_boxes(&scene)
            .into_iter()
            .find(|q| q.background == C.tertiary_container.snapped())
            .expect("the selected item");
        assert_eq!(
            item.rect.width, item_width,
            "under an anchor {anchor_width} wide"
        );
    }
}

/// An item whose label is longer than the row breaks it into lines, and the menu stays as wide as
/// its anchor.
#[test]
fn a_long_label_under_a_wide_anchor_wraps_and_the_menu_stays_as_wide() {
    let open = signal(false);
    let anchor = node_ref();
    let mut ui = start_ui(move || {
        div()
            .child(div().w(400.0).h(40.0).node_ref(anchor))
            .child(styled_menu(
                move || open.get(),
                move || open.set(false),
                vec![vec![
                    menu_item("word ".repeat(40)).selected_when(|| true),
                    menu_item("B"),
                ]],
                MenuStyle::new().anchor(anchor).match_anchor_width(),
            ))
    });
    settle(&mut ui);
    open.set(true);
    let p = open_menu(&mut ui);
    assert_eq!(p.wanted.width, 400, "{:?}", p.wanted);
    let scene = settled_popup(&mut ui);
    let item = all_boxes(&scene)
        .into_iter()
        .find(|q| q.background == C.tertiary_container.snapped())
        .expect("the selected item");
    assert_eq!(item.rect.width, 392);
    // More than one line, which is 44 high: the label is longer than the row.
    assert!(item.rect.height > 44, "{:?}", item.rect);
}

#[test]
fn a_dropdown_menu_goes_as_high_as_its_style_says() {
    let value = signal("Item 0".to_string());
    let mut ui = start_ui(move || {
        div().child(dropdown_field(
            value,
            (0..100).map(|i| format!("Item {i}")).collect(),
            TextFieldStyle::new().menu_max_height(200.0),
            false,
        ))
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    let shown = popups_shown(&mut ui);
    assert_eq!(shown.len(), 1);
    assert!(shown[0].wanted.height <= 200, "{:?}", shown[0].wanted);
}

/// Three numbers with what they say.
fn numbers() -> Vec<(u32, String)> {
    vec![
        (1, "One".to_string()),
        (2, "Two".to_string()),
        (3, "Three".to_string()),
    ]
}

/// How many glyphs each run of the field's text has: the color of what is typed in a field.
fn said(scene: &anti_webui::core::scene::Scene) -> Vec<usize> {
    glyphs(scene)
        .into_iter()
        .filter(|g| g.color == C.on_surface.snapped())
        .map(|g| g.glyphs.len())
        .collect()
}

/// Where row `i` of a menu shown with [`open_menu`] is, in the window: 2 down into the group, and
/// 44 high with 2 between rows.
fn row_at(p: &PopupParams, i: usize) -> (f32, f32) {
    (
        p.geometry.x as f32 + 30.0,
        100.0 + p.geometry.y as f32 + 2.0 + 46.0 * i as f32 + 22.0,
    )
}

fn closed(ui: &mut anti_webui::core::Ui) -> bool {
    ui.update();
    ui.take_requests()
        .iter()
        .any(|r| matches!(r, PlatformRequest::ClosePopup(_)))
}

#[test]
fn a_typed_dropdown_says_what_its_value_is_and_chooses_values() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |v| v.to_string(),
            TextFieldStyle::new().label("Number"),
            false,
        ))
    });
    let scene = settle(&mut ui);
    assert_eq!(said(&scene), vec![3], "Two");
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    let p = open_menu(&mut ui);
    let menu = settled_popup(&mut ui);
    let marked = all_boxes(&menu)
        .into_iter()
        .filter(|q| q.background == C.tertiary_container.snapped())
        .collect::<Vec<_>>();
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0].rect.y, p.geometry.y + 2 + 46, "the second row");
    let (x, y) = row_at(&p, 2);
    click(&mut ui, x, y);
    assert_eq!(value.get(), 3);
    let scene = settle(&mut ui);
    assert_eq!(said(&scene), vec![5], "Three");
}

#[test]
fn a_value_with_no_option_shows_the_fallback_and_marks_nothing() {
    let value = signal(7u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |_| "(custom)".to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    let scene = settle(&mut ui);
    assert_eq!(said(&scene), vec![8], "(custom)");
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    open_menu(&mut ui);
    let menu = settled_popup(&mut ui);
    assert!(
        !all_boxes(&menu)
            .iter()
            .any(|q| q.background == C.tertiary_container.snapped())
    );
    // Nothing is lit, so the keys start from the first.
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 1);
}

#[test]
fn the_keys_open_a_typed_dropdown_on_its_value_and_give_the_focus_back() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |v| v.to_string(),
            TextFieldStyle::new().label("Number"),
            false,
        ))
    });
    settle(&mut ui);
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::ArrowDown);
    open_menu(&mut ui);
    let scene = settle(&mut ui);
    let line = colored(&scene, C.primary)
        .into_iter()
        .find(|q| q.rect.width == 280)
        .expect("the line, in the color of the focus while the menu is open");
    assert_eq!(line.rect.height, 2);
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 3, "on from the value");
    settle(&mut ui);
    assert!(popups_shown(&mut ui).is_empty());
    key(&mut ui, NamedKey::Space);
    assert_eq!(
        popups_shown(&mut ui).len(),
        1,
        "the field has the keys again"
    );
}

#[test]
fn a_typed_dropdown_opened_again_while_its_menu_fades_takes_the_keys() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::ArrowDown);
    open_menu(&mut ui);
    settle(&mut ui);
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 3);
    // At once: the menu is still fading out, so it is not built again.
    key(&mut ui, NamedKey::ArrowDown);
    assert!(popups_shown(&mut ui).is_empty());
    key(&mut ui, NamedKey::ArrowUp);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 2, "the keys went to the menu");
}

#[test]
fn a_typed_dropdown_closed_with_tab_and_opened_again_while_it_fades_opens_on_its_value() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::ArrowDown);
    open_menu(&mut ui);
    settle(&mut ui);
    // The keys go to Three, and Tab closes the menu without a choice.
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::Tab);
    assert_eq!(value.get(), 2);
    // At once: the menu is still fading out, so it is not built again.
    key(&mut ui, NamedKey::ArrowDown);
    assert!(popups_shown(&mut ui).is_empty());
    key(&mut ui, NamedKey::ArrowDown);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 3, "on from the value, Two");
}

/// A key held down opens the menu once: a press that repeats does not open it again.
#[test]
fn a_key_held_down_opens_a_typed_dropdown_once() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::Enter);
    open_menu(&mut ui);
    settle(&mut ui);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 2, "the lit row, the value");
    settle(&mut ui);
    assert!(popups_shown(&mut ui).is_empty());
    key_repeated(&mut ui, NamedKey::Enter);
    assert!(popups_shown(&mut ui).is_empty(), "a press that repeats");
    key(&mut ui, NamedKey::Space);
    assert_eq!(
        popups_shown(&mut ui).len(),
        1,
        "the field still has the keys"
    );
}

#[test]
fn a_typed_dropdown_whose_options_change_closes_its_menu_at_once() {
    let value = signal("b");
    let german = signal(false);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            move || {
                if german.get() {
                    vec![("a", "Apfel".to_string()), ("b", "Birne".to_string())]
                } else {
                    vec![("a", "Apple".to_string()), ("b", "Banana".to_string())]
                }
            },
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    let scene = settle(&mut ui);
    assert_eq!(said(&scene), vec![6], "Banana");
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    open_menu(&mut ui);
    settle(&mut ui);
    german.set(true);
    assert!(closed(&mut ui), "without fading out");
    let scene = settle(&mut ui);
    assert_eq!(said(&scene), vec![5], "Birne");
    click(&mut ui, 100.0, 28.0);
    assert_eq!(
        popups_shown(&mut ui).len(),
        1,
        "built again, with the new options"
    );
}

#[test]
fn a_typed_dropdown_with_no_options_or_disabled_does_not_open() {
    let value = signal(1u32);
    let none = node_ref();
    let off = node_ref();
    let mut ui = start_ui(move || {
        div()
            .flex()
            .flex_col()
            .child(typed_dropdown_field(
                value,
                Vec::new,
                |v| v.to_string(),
                TextFieldStyle::new().input_ref(none),
                false,
            ))
            .child(typed_dropdown_field(
                value,
                numbers,
                |v| v.to_string(),
                TextFieldStyle::new().input_ref(off).disabled_when(|| true),
                false,
            ))
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    for (y, input) in [(28.0, none), (56.0 + 28.0, off)] {
        click(&mut ui, 100.0, y);
        assert!(popups_shown(&mut ui).is_empty(), "a press at {y}");
        input.focus();
        ui.update();
        for k in [NamedKey::ArrowDown, NamedKey::Enter, NamedKey::Space] {
            key(&mut ui, k);
            assert!(popups_shown(&mut ui).is_empty(), "{k:?} at {y}");
        }
    }
}

#[test]
fn a_choice_the_value_refuses_leaves_the_field_as_it_was() {
    let held = signal(1u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            Binding::new(move || held.get(), |_| {}),
            || vec![(1u32, "One".to_string()), (2, "Second".to_string())],
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    let p = open_menu(&mut ui);
    settle(&mut ui);
    let (x, y) = row_at(&p, 1);
    click(&mut ui, x, y);
    let scene = settle(&mut ui);
    assert_eq!(said(&scene), vec![3], "One");
}

#[test]
fn equal_labels_mark_only_the_equal_value() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            || vec![(1u32, "Same".to_string()), (2, "Same".to_string())],
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    let p = open_menu(&mut ui);
    let menu = settled_popup(&mut ui);
    let marked = all_boxes(&menu)
        .into_iter()
        .filter(|q| q.background == C.tertiary_container.snapped())
        .collect::<Vec<_>>();
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0].rect.y, p.geometry.y + 2 + 46, "the second row");
}

/// A row sets its own value: what it says is not what is chosen, so the second of two rows that
/// say the same sets the second value.
#[test]
fn a_row_among_equal_labels_chooses_its_own_value() {
    let value = signal(1u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            || vec![(1u32, "Same".to_string()), (2, "Same".to_string())],
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    let p = open_menu(&mut ui);
    settled_popup(&mut ui);
    let (x, y) = row_at(&p, 1);
    click(&mut ui, x, y);
    assert_eq!(value.get(), 2);
}

#[test]
fn the_pointer_over_a_typed_dropdown_is_a_hand() {
    let value = signal(1u32);
    let typed = signal(String::new());
    let mut ui = start_ui(move || {
        div()
            .flex()
            .flex_col()
            .child(typed_dropdown_field(
                value,
                numbers,
                |v| v.to_string(),
                TextFieldStyle::new(),
                false,
            ))
            .child(text_field(typed, TextFieldStyle::new()))
    });
    settle(&mut ui);
    ui.take_requests();
    let cursor = |ui: &mut anti_webui::core::Ui| {
        ui.take_requests().into_iter().rev().find_map(|r| match r {
            PlatformRequest::SetCursor(c) => Some(c),
            _ => None,
        })
    };
    pointer_at(&mut ui, 100.0, 28.0);
    assert_eq!(cursor(&mut ui), Some(CursorIcon::Pointer));
    pointer_at(&mut ui, 100.0, 56.0 + 28.0);
    assert_eq!(cursor(&mut ui), Some(CursorIcon::Text), "a text field's");
}

/// A typed dropdown that is off has the arrow over it, over its own arrow too, and only the
/// primary button opens one that is on.
#[test]
fn only_the_primary_button_opens_a_typed_dropdown_and_one_off_has_no_hand() {
    let value = signal(1u32);
    let mut ui = start_ui(move || {
        div()
            .flex()
            .flex_col()
            .child(typed_dropdown_field(
                value,
                numbers,
                |v| v.to_string(),
                TextFieldStyle::new(),
                false,
            ))
            .child(typed_dropdown_field(
                value,
                numbers,
                |v| v.to_string(),
                TextFieldStyle::new().disabled_when(|| true),
                false,
            ))
    });
    settle(&mut ui);
    ui.take_requests();
    let cursor = |ui: &mut anti_webui::core::Ui| {
        ui.take_requests().into_iter().rev().find_map(|r| match r {
            PlatformRequest::SetCursor(c) => Some(c),
            _ => None,
        })
    };
    // The arrow's box is 48 wide, 4 from the end of the 280 of the field.
    for (x, y, wanted) in [
        (100.0, 28.0, CursorIcon::Pointer),
        (252.0, 56.0 + 28.0, CursorIcon::Default),
        (252.0, 28.0, CursorIcon::Pointer),
        (100.0, 56.0 + 28.0, CursorIcon::Default),
    ] {
        pointer_at(&mut ui, x, y);
        assert_eq!(cursor(&mut ui), Some(wanted), "at {x}, {y}");
    }
    popups_shown(&mut ui);
    pointer_at(&mut ui, 100.0, 28.0);
    for pressed in [true, false] {
        pointer_button(&mut ui, 100.0, 28.0, pressed, PointerButton::Secondary);
    }
    assert!(popups_shown(&mut ui).is_empty(), "the secondary button");
    click(&mut ui, 100.0, 28.0);
    assert_eq!(popups_shown(&mut ui).len(), 1, "the primary button");
}

/// What is typed and the text after it take the family; the label above stays in Roboto Flex.
#[test]
fn what_is_typed_can_be_in_another_family() {
    let value = signal("abc".to_string());
    let mut ui = start_ui(move || {
        div().child(outlined_text_field(
            value,
            TextFieldStyle::new()
                .label("Name")
                .suffix("kg")
                .font_family("monospace"),
        ))
    });
    let scene = settle(&mut ui);
    assert_eq!(fonts_of(&scene, 4), [ROBOTO_FLEX], "the label");
    let typed = fonts_of(&scene, 3);
    assert_eq!(typed.len(), 1);
    assert_ne!(typed[0], ROBOTO_FLEX, "what is typed");
    let suffix = fonts_of(&scene, 2);
    assert_eq!(suffix.len(), 1);
    assert_ne!(suffix[0], ROBOTO_FLEX, "the suffix");
}

/// A dropdown says what is chosen, and its menu says the options, in the family of its style.
#[test]
fn a_dropdown_says_its_options_in_the_family_of_its_style() {
    let value = signal("One".to_string());
    let mut ui = start_ui(move || {
        div().child(dropdown_field(
            value,
            vec!["One".to_string(), "Two".to_string()],
            TextFieldStyle::new().font_family("monospace"),
            false,
        ))
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    open_menu(&mut ui);
    settle(&mut ui);
    let frame = ui.paint_frame(std::time::Instant::now());
    let field = fonts_of(&frame.window, 3);
    assert_eq!(field.len(), 1);
    assert_ne!(field[0], ROBOTO_FLEX, "what is chosen");
    assert_eq!(frame.popups.len(), 1);
    let items = fonts_of(&frame.popups[0].1, 3);
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|&f| f != ROBOTO_FLEX), "{items:?}");
}

/// A typed dropdown too: what is chosen and the options are drawn from the font that text in that
/// family and of that weight is drawn from beside them (what is typed is 400, a label 500; a
/// family may have a file for each weight).
#[test]
fn a_typed_dropdown_says_its_options_in_the_family_of_its_style() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div()
            .flex()
            .flex_col()
            .child(typed_dropdown_field(
                value,
                numbers,
                |v| v.to_string(),
                TextFieldStyle::new().font_family("monospace"),
                false,
            ))
            .child(
                div()
                    .font_family("monospace")
                    .font_weight(FontWeight(400))
                    .child(text("abcdefg")),
            )
            .child(
                div()
                    .font_family("monospace")
                    .font_weight(FontWeight(500))
                    .child(text("abcdefghi")),
            )
    });
    settle(&mut ui);
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    open_menu(&mut ui);
    settle(&mut ui);
    let frame = ui.paint_frame(std::time::Instant::now());
    let regular = fonts_of(&frame.window, 7);
    let medium = fonts_of(&frame.window, 9);
    assert_eq!((regular.len(), medium.len()), (1, 1));
    assert_eq!(fonts_of(&frame.window, 3), regular, "Two, what is chosen");
    assert_eq!(frame.popups.len(), 1);
    let popup = &frame.popups[0].1;
    assert_eq!(fonts_of(popup, 3), vec![medium[0]; 2], "One and Two");
    assert_eq!(fonts_of(popup, 5), medium, "Three");
}

/// The label, the line below it and the text after it: all in the family the style gives, and in
/// Roboto Flex without one.
#[test]
fn a_menu_can_say_its_items_in_another_family() {
    let fonts = |style: MenuStyle| {
        let open = signal(false);
        let mut ui = start_ui(move || {
            div().w(100.0).h(40.0).child(styled_menu(
                move || open.get(),
                move || open.set(false),
                vec![vec![
                    menu_item("Cut").supporting("Moves").trailing("Ctrl+X"),
                ]],
                style,
            ))
        });
        settle(&mut ui);
        open.set(true);
        open_menu(&mut ui);
        settle(&mut ui);
        let frame = ui.paint_frame(std::time::Instant::now());
        let popup = &frame.popups[0].1;
        [3, 5, 6].map(|letters| fonts_of(popup, letters))
    };
    let roboto = vec![ROBOTO_FLEX];
    assert_eq!(
        fonts(MenuStyle::new()),
        [roboto.clone(), roboto.clone(), roboto]
    );
    for runs in fonts(MenuStyle::new().font_family("monospace")) {
        assert_eq!(runs.len(), 1);
        assert_ne!(runs[0], ROBOTO_FLEX);
    }
}

/// The longest label of a keyboard layout's variant in xkeyboard-config, as MinkaConf says it:
/// 78 characters, far wider than a field.
const LONG_LABEL: &str =
    "Portuguese (Brazil, IBM/Lenovo ThinkPad, no dead keys)  —  thinkpad_nodeadkeys";

/// "…" in the text of a field, which is in Roboto Flex at the size of `BODY_LARGE`: its glyph and
/// how wide it is.
fn field_mark() -> (u32, f32) {
    let style = Style::default()
        .font_family(anti_webui_md3e::typography::FONT_FAMILY)
        .text_size(16.0_f32)
        .letter_spacing(0.5_f32);
    let shaped = anti_webui::core::text::shape_glyphs("…", &style);
    (shaped.runs[0].glyphs[0].id, shaped.width)
}

/// The runs of the text of a field, in the color of what is typed in it.
fn field_runs(scene: &anti_webui::core::scene::Scene) -> Vec<anti_webui::core::scene::GlyphRun> {
    glyphs(scene)
        .into_iter()
        .filter(|g| g.color == C.on_surface.snapped())
        .collect()
}

/// What a field 280 wide shows of a value too long for it: what is kept, then "…" alone, which
/// ends before the 48 + 4 of the arrow at the end of the field.
fn ends_in_a_mark(scene: &anti_webui::core::scene::Scene) {
    let runs = field_runs(scene);
    let counts: Vec<usize> = runs.iter().map(|r| r.glyphs.len()).collect();
    let (id, width) = field_mark();
    let mark = runs.last().expect("the value").glyphs[0];
    assert_eq!(counts.last(), Some(&1), "the mark alone: {counts:?}");
    assert_eq!(mark.id, id, "it is the mark");
    let kept: Vec<_> = runs[..runs.len() - 1]
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .collect();
    assert!(!kept.is_empty() && kept.len() < LONG_LABEL.chars().count());
    assert!(kept.iter().all(|g| g.x < mark.x));
    assert!(
        mark.x + width <= 228.5,
        "inside the text, before the arrow: {} + {width}",
        mark.x
    );
}

#[test]
fn a_typed_dropdown_value_too_long_for_its_field_ends_in_an_ellipsis() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            || vec![(1, "One".to_string()), (2, LONG_LABEL.to_string())],
            |v| v.to_string(),
            TextFieldStyle::new().label("Variant"),
            false,
        ))
    });
    let scene = settle(&mut ui);
    ends_in_a_mark(&scene);
    // The menu says it whole.
    popups_shown(&mut ui);
    click(&mut ui, 100.0, 28.0);
    open_menu(&mut ui);
    let menu = settled_popup(&mut ui);
    let (id, _) = field_mark();
    assert!(
        !all_glyphs(&menu)
            .iter()
            .any(|r| r.glyphs.iter().any(|g| g.id == id))
    );
}

#[test]
fn a_typed_dropdown_value_ends_in_an_ellipsis_again_once_tab_has_gone_through_it() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div()
            .child(typed_dropdown_field(
                value,
                || vec![(1, "One".to_string()), (2, LONG_LABEL.to_string())],
                |v| v.to_string(),
                TextFieldStyle::new().label("Variant"),
                false,
            ))
            .child(div().w(10.0).h(10.0).focusable())
    });
    ends_in_a_mark(&settle(&mut ui));
    // Tab selects all of the value, which scrolls the field to its end.
    key(&mut ui, NamedKey::Tab);
    settle(&mut ui);
    key(&mut ui, NamedKey::Tab);
    ends_in_a_mark(&settle(&mut ui));
}

#[test]
fn a_dropdown_value_too_long_for_its_field_ends_in_an_ellipsis() {
    let value = signal(LONG_LABEL.to_string());
    let mut ui = start_ui(move || {
        div().child(dropdown_field(
            value,
            vec![LONG_LABEL.to_string(), "Short".to_string()],
            TextFieldStyle::new().label("Variant"),
            false,
        ))
    });
    let scene = settle(&mut ui);
    ends_in_a_mark(&scene);
}

#[test]
fn a_text_field_does_not_end_what_is_typed_in_an_ellipsis() {
    let value = signal(LONG_LABEL.to_string());
    let mut ui = start_ui(move || {
        div().child(outlined_text_field(
            value,
            TextFieldStyle::new().label("Name"),
        ))
    });
    let scene = settle(&mut ui);
    let (id, _) = field_mark();
    let runs = field_runs(&scene);
    assert!(!runs.is_empty());
    assert!(!runs.iter().any(|r| r.glyphs.iter().any(|g| g.id == id)));
}

/// How many state layers a scene draws, in the layers in it too.
fn state_layers(scene: &anti_webui::core::scene::Scene) -> usize {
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

/// Three numbers on 2, opened by the keys once to learn where "Three" is, closed again, and the
/// pointer left resting there.
fn resting_on_three(value: Signal<u32>) -> (anti_webui::core::Ui, (f32, f32)) {
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::ArrowDown);
    let p = open_menu(&mut ui);
    settle(&mut ui);
    key(&mut ui, NamedKey::Escape);
    settle(&mut ui);
    assert!(popups_shown(&mut ui).is_empty());
    let (x, y) = row_at(&p, 2);
    pointer_at(&mut ui, x, y);
    (ui, (x, y))
}

#[test]
fn a_typed_dropdown_the_keys_open_under_a_resting_pointer_picks_its_value() {
    let value = signal(2u32);
    let (mut ui, (x, y)) = resting_on_three(value);
    key(&mut ui, NamedKey::ArrowDown);
    open_menu(&mut ui);
    settle(&mut ui);
    // The platform says the pointer came in where it was.
    pointer_at(&mut ui, x, y);
    key(&mut ui, NamedKey::Enter);
    assert_eq!(
        value.get(),
        2,
        "the value, which the keys are on, not the row under the pointer"
    );
    settle(&mut ui);
    assert!(closed(&mut ui), "choosing closed it");
}

#[test]
fn no_hover_layer_under_a_resting_pointer_until_it_moves() {
    let value = signal(2u32);
    let (mut ui, (x, y)) = resting_on_three(value);
    key(&mut ui, NamedKey::ArrowDown);
    open_menu(&mut ui);
    let away = state_layers(&settled_popup(&mut ui));
    pointer_at(&mut ui, x, y);
    assert_eq!(
        state_layers(&settled_popup(&mut ui)),
        away,
        "none under a pointer that has not moved"
    );
    pointer_at(&mut ui, x + 2.0, y);
    assert_eq!(
        state_layers(&settled_popup(&mut ui)),
        away + 1,
        "the hover layer of the row it moved on"
    );
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 3, "the row it moved on");
}

#[test]
fn a_typed_dropdown_opened_again_while_it_fades_shows_no_hover_until_the_pointer_moves() {
    let value = signal(2u32);
    let mut ui = start_ui(move || {
        div().child(typed_dropdown_field(
            value,
            numbers,
            |v| v.to_string(),
            TextFieldStyle::new(),
            false,
        ))
    });
    settle(&mut ui);
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::ArrowDown);
    let p = open_menu(&mut ui);
    let away = state_layers(&settled_popup(&mut ui));
    let (x, y) = row_at(&p, 2);
    pointer_at(&mut ui, x, y);
    assert_eq!(state_layers(&settled_popup(&mut ui)), away + 1, "hovered");
    // Tab closes it; at once, while it is still fading out, it is not built again.
    key(&mut ui, NamedKey::Tab);
    key(&mut ui, NamedKey::ArrowDown);
    assert!(popups_shown(&mut ui).is_empty(), "not built again");
    pointer_at(&mut ui, x, y);
    assert_eq!(
        state_layers(&settled_popup(&mut ui)),
        away,
        "no hover under the pointer it opened under"
    );
    key(&mut ui, NamedKey::Enter);
    assert_eq!(value.get(), 2, "the row it opened on");
}
