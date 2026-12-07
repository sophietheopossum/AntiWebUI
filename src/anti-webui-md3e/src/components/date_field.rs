//! Date fields: an outlined text field for a date that is typed, with a calendar to pick one from
//! that opens under it. See `docs/design/20-md3e-components.md`.

use super::button::ButtonSize;
use super::date_picker::{Date, DateFormat, DatePickerStyle, date_picker};
use super::icon_button::{IconButtonStyle, styled_icon_button};
use super::menu::Metrics;
use super::surface::{elevation_shadows, when};
use super::text_field::{TextFieldStyle, held_for_a_shortcut, outlined_text_field};
use crate::color::color_scheme;
use crate::density::{building_at, density};
use crate::icons;
use anti_webui::prelude::*;

/// How a date field looks, how it writes a date, and what it says when what is typed is not one.
pub struct DateFieldStyle {
    field: TextFieldStyle,
    calendar: DatePickerStyle,
    format: DateFormat,
    invalid: String,
}

impl Default for DateFieldStyle {
    fn default() -> Self {
        Self {
            field: TextFieldStyle::new(),
            calendar: DatePickerStyle::new(),
            format: DateFormat::default(),
            invalid: "Not a date".to_string(),
        }
    }
}

impl DateFieldStyle {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the field says and has around the text, as for [`outlined_text_field`], but for its
    /// trailing icon, which is the calendar's button. A complaint it has comes before the field's
    /// own, that what is typed is not a date.
    pub fn field(mut self, style: TextFieldStyle) -> Self {
        self.field = style;
        self
    }

    /// The calendar: the day it marks as today and the day its weeks start on, say. It has no
    /// title and no date above the month.
    pub fn calendar(mut self, style: DatePickerStyle) -> Self {
        self.calendar = style;
        self
    }

    /// How a date picked in the calendar is written into the field, and one typed in the other
    /// form once it is entered: [`DateFormat::Iso`] unless set.
    pub fn format(mut self, format: DateFormat) -> Self {
        self.format = format;
        self
    }

    /// What the field says below it while what is typed is not a date: "Not a date" unless set.
    pub fn invalid_text(mut self, text: impl Into<String>) -> Self {
        self.invalid = text.into();
        self
    }
}

/// An outlined text field for a date, bound to `value`, the text as it is typed; the app reads the
/// date from it with [`Date::parse`], which takes d/M/yyyy and yyyy-mm-dd. Once Enter is pressed or
/// the field is left, a date typed in the form the style's format does not write is written in
/// it, and a text that is not a date is left as it is, and the field is in the error colors and
/// says so below until something is typed again. An empty field is no error. An Enter held with
/// Ctrl, Alt or the logo key does neither: it is a shortcut of what is around the field.
///
/// The calendar button at its end opens a calendar under it, on the month of the date it holds:
/// a day picked there is written into the field in the style's format, and the field gets the
/// focus back. A press outside of the calendar and Escape close it. It is as compact as the field
/// was built.
pub fn date_field(value: Signal<String>, style: DateFieldStyle) -> Div {
    let DateFieldStyle {
        mut field,
        calendar,
        format,
        invalid,
    } = style;
    let built_at = density();
    let input = *field.input_ref.get_or_insert_with(node_ref);
    let off = when(field.disabled.clone());
    let open = signal(false);
    let date = memo(move || value.with(|t| Date::parse(t)));
    let write = move |d: Date| {
        let written = format.write(d);
        if value.with_untracked(|v| *v != written) {
            input.set_text(&written, (written.len(), written.len()));
            value.set(written);
        }
    };
    let entered = move || {
        if let Some(d) = untrack(|| date.get()) {
            write(d);
        }
    };
    let field = field.complaint_once_entered(move || {
        let wrong = date.get().is_none() && value.with(|t| !t.trim().is_empty());
        wrong.then(|| invalid.clone())
    });
    let button = styled_icon_button(
        icons::CALENDAR_TODAY,
        IconButtonStyle::standard()
            .size(ButtonSize::Small)
            .disabled_when(move || off()),
    )
    .access(|a| a.label("Choose a date"))
    .on_click(move |_| open.update(|o| *o = !*o));
    let field = field.trailing(button).on_focus_change(move |on| {
        if !on {
            entered();
        }
    });
    let pick = move |d: Date| {
        write(d);
        open.set(false);
        input.focus();
    };
    let anchor = node_ref();
    let opened = show(
        move || open.get(),
        move || {
            let calendar = calendar.clone().no_header();
            building_at(built_at, || {
                let corner = Metrics::now().group_corners.0;
                popup()
                    .kind(PopupKind::Menu)
                    .placement(Placement::BelowStart)
                    .gap(4)
                    .anchor(anchor)
                    .on_dismiss(move || open.set(false))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .rounded(corner)
                            .overflow_hidden()
                            .shadows(elevation_shadows(2.0))
                            .dyn_style(|s| s.bg(color_scheme().surface_container_high))
                            .child(date_picker(move || date.get(), pick, calendar)),
                    )
            })
        },
    );
    outlined_text_field(value, field)
        .node_ref(anchor)
        .on_key_down(move |e| {
            if matches!(e.key, Key::Named(NamedKey::Enter)) && !held_for_a_shortcut(e) {
                entered();
            }
        })
        .child(opened)
}
