//! The compact density. See `docs/design/20-md3e-components.md`. Each test runs on a thread of its
//! own, and the density belongs to the thread.

mod common;

use anti_webui::prelude::*;
use anti_webui_md3e::components::{
    ButtonStyle, CheckState, CheckboxStyle, DrawerItemStyle, RadioStyle, TextFieldStyle, checkbox,
    connected_button_group, dropdown_field, icon_button, outlined_button, outlined_text_field,
    radio_button, slider, styled_checkbox, styled_drawer_item, styled_radio_button,
    styled_tri_state_checkbox, switch, tab, tabs, tri_state_checkbox, typed_dropdown_field,
};
use anti_webui_md3e::{Density, density, icons, set_density};
use common::*;

/// The sizes a text field, a dropdown, a button, a group of buttons, a switch, a slider, an icon
/// button and a row of tabs take.
fn sizes() -> Vec<(f32, f32)> {
    let sizes = signal(vec![(0.0f32, 0.0f32); 8]);
    let at = move |i: usize| move |w: f32, h: f32| sizes.update(|s| s[i] = (w, h));
    let mut ui = start_ui(move || {
        let text = signal("text".to_string());
        let chosen = signal("One".to_string());
        div()
            .flex()
            .flex_col()
            .items_start()
            .child(outlined_text_field(text, TextFieldStyle::new()).on_resized(at(0)))
            .child(
                dropdown_field(chosen, vec!["One".into()], TextFieldStyle::new(), true)
                    .on_resized(at(1)),
            )
            .child(outlined_button("Close").on_resized(at(2)))
            .child(
                connected_button_group(["A", "B"], ButtonStyle::tonal(), |i| i == 0, |_| {})
                    .on_resized(at(3)),
            )
            .child(switch(signal(true)).on_resized(at(4)))
            .child(slider(signal(0.5f32)).on_resized(at(5)))
            .child(icon_button(icons::ADD).on_resized(at(6)))
            .child(tabs(vec![tab("One"), tab("Two")], signal(0usize)).on_resized(at(7)))
    });
    settle(&mut ui);
    sizes.get()
}

#[test]
fn components_are_as_big_as_compose_has_them_by_default() {
    assert_eq!(density(), Density::Standard);
    let s = sizes();
    assert_eq!(s[0].1, 56.0);
    assert_eq!(s[1].1, 56.0);
    assert_eq!(s[2].1, 40.0);
    assert_eq!(s[3].1, 40.0);
    assert_eq!(s[4], (52.0, 48.0));
    assert_eq!(s[5].1, 48.0);
    assert_eq!(s[6], (40.0, 40.0));
    assert_eq!(s[7].1, 48.0);
}

#[test]
fn compact_components_are_smaller() {
    set_density(Density::Compact);
    let s = sizes();
    assert_eq!(s[0].1, 36.0);
    assert_eq!(s[1].1, 36.0);
    assert_eq!(s[2].1, 32.0);
    assert_eq!(s[3].1, 32.0);
    assert_eq!(s[4], (40.0, 28.0));
    assert_eq!(s[5].1, 28.0);
    assert_eq!(s[6], (32.0, 32.0));
    assert_eq!(s[7].1, 36.0);
}

#[test]
fn the_label_of_a_compact_field_floats_on_its_outline() {
    set_density(Density::Compact);
    let value = signal("text".to_string());
    let mut ui = start_ui(move || {
        div().p(20.0).child(outlined_text_field(
            value,
            TextFieldStyle::new().label("Name"),
        ))
    });
    let scene = settle(&mut ui);
    let outline = shaders(&scene).pop().expect("the outline");
    assert_eq!((outline.rect.y, outline.rect.height), (20, 36));
    let label = glyphs(&scene)
        .into_iter()
        .find(|g| g.size == 11.0)
        .expect("the label, small");
    // Its line, 14 high, is across the outline: so is the baseline.
    let baseline = label.glyphs[0].y;
    assert!((baseline - 20.0).abs() <= 7.0, "{baseline}");
    assert!(
        glyphs(&scene).iter().any(|g| g.size == 13.0),
        "what is typed, in the compact body"
    );
}

/// As high as the compact tabs and fields, and as round; a 20 icon, then 8 to a 13 label. An item
/// without an icon starts with its label.
#[test]
fn compact_drawer_items_are_smaller_and_need_no_icon() {
    set_density(Density::Compact);
    let mut ui = start_ui(move || {
        div()
            .w(200.0)
            .flex()
            .flex_col()
            .child(styled_drawer_item(
                "Inbox",
                || true,
                DrawerItemStyle::new().icon(icons::INBOX),
            ))
            .child(styled_drawer_item("Sent", || true, DrawerItemStyle::new()))
    });
    let scene = settle(&mut ui);
    let items = colored(&scene, C.selected_container);
    assert_eq!(items.len(), 2);
    for item in &items {
        assert_eq!(item.rect.height, 36);
        assert_eq!(item.radii, [18.0; 4]);
    }
    let runs = all_glyphs(&scene);
    let mut sizes: Vec<f32> = runs.iter().map(|g| g.size).collect();
    sizes.sort_by(f32::total_cmp);
    assert_eq!(sizes, [13.0, 13.0, 20.0], "two labels and one icon");
    let start = |letters: usize| {
        runs.iter()
            .find(|g| g.glyphs.len() == letters && g.size == 13.0)
            .expect("the label")
            .glyphs[0]
            .x
    };
    let (with_icon, without) = (items[0].rect.x as f32, items[1].rect.x as f32);
    assert!((start(5) - with_icon - 40.0).abs() < 0.5, "12, the icon, 8");
    assert!((start(4) - without - 12.0).abs() < 0.5, "12 in");
}

/// The parts of a compact checkbox or radio button (`choice_parts`): a 28 square, as high as a
/// compact button, round the same 20 mark, with a state layer as big, centered on the mark, and
/// the focus ring ending where the square does.
const COMPACT_CHOICE: [(i32, i32, i32, i32); 4] = [
    (0, 0, 28, 28),
    (4, 4, 20, 20),
    (0, 0, 28, 28),
    (0, 0, 28, 28),
];

#[test]
fn compact_checkboxes_and_radio_buttons_are_a_28_square_round_the_same_mark() {
    set_density(Density::Compact);
    let middle = |(x, y, w, h): (i32, i32, i32, i32)| (2 * x + w, 2 * y + h);
    for parts in [
        choice_parts(|| checkbox(signal(false))),
        choice_parts(|| tri_state_checkbox(signal(CheckState::Off))),
        choice_parts(|| radio_button(signal(0), 1)),
    ] {
        assert_eq!(parts, COMPACT_CHOICE);
        assert_eq!(middle(parts[2]), middle(parts[1]), "the layer on the mark");
    }
}

/// Two compact checkboxes one under the other: each takes the pointer in its 28 square, and
/// nothing beside it does.
#[test]
fn a_compact_checkbox_takes_the_pointer_in_its_square() {
    set_density(Density::Compact);
    let (first, second) = (signal(false), signal(false));
    let mut ui = start_ui(move || {
        div()
            .flex()
            .flex_col()
            .items_start()
            .child(checkbox(first))
            .child(checkbox(second))
    });
    click(&mut ui, 14.0, 27.0);
    assert_eq!((first.get(), second.get()), (true, false));
    click(&mut ui, 14.0, 29.0);
    assert_eq!((first.get(), second.get()), (true, true));
    click(&mut ui, 29.0, 14.0);
    assert_eq!((first.get(), second.get()), (true, true), "beside it");
}

/// `compact()` on the style makes one compact in an app at the standard density, and leaves the
/// density as it is.
#[test]
fn a_checkbox_or_radio_button_can_be_compact_at_the_standard_density() {
    assert_eq!(density(), Density::Standard);
    let compact = || CheckboxStyle::new().compact();
    assert_eq!(
        choice_parts(move || styled_checkbox(signal(false), compact())),
        COMPACT_CHOICE
    );
    assert_eq!(
        choice_parts(move || styled_tri_state_checkbox(signal(CheckState::Off), compact())),
        COMPACT_CHOICE
    );
    assert_eq!(
        choice_parts(|| styled_radio_button(signal(0), 1, RadioStyle::new().compact())),
        COMPACT_CHOICE
    );
    assert_eq!(density(), Density::Standard);
    assert_eq!(choice_parts(|| checkbox(signal(false)))[0], (0, 0, 48, 48));
}

/// How high a typed dropdown is under the density this thread has.
fn typed_dropdown_height() -> f32 {
    let height = signal(0.0f32);
    let mut ui = start_ui(move || {
        div().flex().flex_col().items_start().child(
            typed_dropdown_field(
                signal(1u32),
                || vec![(1u32, "One".to_string())],
                |v| v.to_string(),
                TextFieldStyle::new(),
                true,
            )
            .on_resized(move |_, h| height.set(h)),
        )
    });
    settle(&mut ui);
    height.get()
}

#[test]
fn a_typed_dropdown_is_as_high_as_a_text_field_of_its_density() {
    assert_eq!(typed_dropdown_height(), 56.0);
    set_density(Density::Compact);
    assert_eq!(typed_dropdown_height(), 36.0);
}
