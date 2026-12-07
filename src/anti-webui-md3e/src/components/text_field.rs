//! Text fields, filled and outlined, with a label that floats. Sizes, colors and timing are those of
//! Jetpack Compose. See `docs/design/20-md3e-components.md`.

use super::icon::sized_icon;
use super::menu::{MenuItem, MenuStyle, menu_item, rebuilt_menu, styled_menu};
use super::surface::{When, when};
use crate::color::{ColorScheme, color_scheme};
use crate::icons;
use crate::motion::{fast_effects, fast_spatial, slow_effects};
use crate::typography::{FONT_FAMILY, TextStyle};
use anti_webui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

const WIDTH: f32 = 280.0;

/// How high the menu of a [`typed_dropdown_field`] goes before it scrolls, unless its style says
/// otherwise: as high as the standard pull-down list.
pub(super) const MENU_HEIGHT: f32 = 280.0;

/// The sizes of a text field of a density.
#[derive(Clone, Copy)]
struct Metrics {
    /// Of one line.
    height: f32,
    /// Before and after the text, and above and below it in an outlined field.
    pad: f32,
    icon_pad: f32,
    icon_box: f32,
    /// Of the dropdown's arrow.
    icon: f32,
    text: TextStyle,
    /// The size and line height of the label above the text.
    small_label: (f32, f32),
    /// Where the label above the text is in a filled field, and the space above and below the
    /// text there.
    filled: (f32, f32, f32),
}

impl Metrics {
    fn now() -> Self {
        if crate::density::compact() {
            Metrics {
                height: 36.0,
                pad: 12.0,
                icon_pad: 2.0,
                icon_box: 32.0,
                icon: 20.0,
                text: TextStyle::COMPACT_BODY,
                small_label: (11.0, 14.0),
                filled: (6.0, 20.0, 6.0),
            }
        } else {
            Metrics {
                height: 56.0,
                pad: 16.0,
                icon_pad: 4.0,
                icon_box: 48.0,
                icon: 24.0,
                text: TextStyle::BODY_LARGE,
                small_label: (12.0, 16.0),
                filled: (8.0, 24.0, 8.0),
            }
        }
    }

    /// Of a field: a filled one with a label has room for it above the text.
    fn field_height(&self, outlined: bool, has_label: bool) -> f32 {
        if outlined || !has_label {
            self.height
        } else {
            self.filled.1 + self.text.line_height + self.filled.2
        }
    }
}

#[derive(ShaderParams, Clone, Copy)]
struct OutlineField {
    color: Color,
    width: f32,
    radius: f32,
    notch_start: f32,
    notch_end: f32,
}

static OUTLINE: Shader<OutlineField> = Shader::new(
    "outline_field",
    include_str!("../../shaders/outline_field.wgsl"),
);

pub(super) fn preload_shaders() {
    OUTLINE.preload();
}

pub(super) fn check_shader() -> Result<(), String> {
    anti_webui::wgpu::check_shader(&OUTLINE)
}

/// What is told the text of a field.
type OnText = Rc<dyn Fn(&str)>;

/// What a text field says and has around the text.
#[derive(Default)]
pub struct TextFieldStyle {
    label: Option<String>,
    placeholder: Option<String>,
    supporting: Option<Rc<dyn Fn() -> String>>,
    leading: Option<View>,
    trailing: Option<View>,
    prefix: Option<String>,
    suffix: Option<String>,
    rows: Option<u32>,
    read_only: bool,
    password: bool,
    on_submit: Option<OnText>,
    error: Option<When>,
    pub(super) disabled: Option<When>,
    pub(super) input_ref: Option<NodeRef>,
    menu_height: Option<f32>,
    pub(super) family: Option<FontFamily>,
    on_input: Option<OnText>,
    on_focus: Option<Rc<dyn Fn(bool)>>,
    complaint: Option<Rc<dyn Fn() -> Option<String>>>,
    /// Something was typed since Enter was pressed or the field was left, for a complaint that
    /// waits for what is typed to be entered.
    typing: Option<Signal<bool>>,
}

impl TextFieldStyle {
    pub fn new() -> Self {
        Self::default()
    }

    /// What it is for: in the field while it is empty, above the text otherwise.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.label = Some(text.into());
        self
    }

    /// An example, while it is empty and has the focus.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// A line below the field, which may change.
    pub fn supporting(mut self, f: impl Fn() -> String + 'static) -> Self {
        self.supporting = Some(Rc::new(f));
        self
    }

    /// Usually an icon.
    pub fn leading(mut self, view: impl IntoView) -> Self {
        self.leading = Some(view.into_view());
        self
    }

    /// Usually an icon button.
    pub fn trailing(mut self, view: impl IntoView) -> Self {
        self.trailing = Some(view.into_view());
        self
    }

    /// A short text in front of what is typed.
    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.prefix = Some(text.into());
        self
    }

    /// A short text after what is typed.
    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.suffix = Some(text.into());
        self
    }

    /// Several lines, at least this many.
    pub fn rows(mut self, rows: u32) -> Self {
        self.rows = Some(rows);
        self
    }

    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// For a password: what is typed shows as dots and can't be copied out.
    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }

    /// Called with the text on Enter (Ctrl+Enter with several rows).
    pub fn on_submit(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_submit = Some(Rc::new(f));
        self
    }

    /// In the error colors while `f` returns true.
    pub fn error_when(mut self, f: impl Fn() -> bool + 'static) -> Self {
        self.error = Some(Rc::new(f));
        self
    }

    /// Doesn't react and looks that way while `f` returns true.
    pub fn disabled_when(mut self, f: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Some(Rc::new(f));
        self
    }

    /// Gives the input itself (not the box around it) to `input_ref`, so that the app can focus
    /// it: `input_ref.focus()`, for a field that should have the keyboard when it is shown.
    pub fn input_ref(mut self, input_ref: NodeRef) -> Self {
        self.input_ref = Some(input_ref);
        self
    }

    /// For a dropdown: the most its menu is high, in logical pixels, past which it scrolls.
    /// [`dropdown_field`] has no such height unless it is given here.
    pub fn menu_max_height(mut self, height: f32) -> Self {
        self.menu_height = Some(height);
        self
    }

    /// The family of what is typed or chosen, and of the text around it, instead of Roboto Flex:
    /// monospace for values that line up with others, say. A dropdown's menu says its options in
    /// it too. The label above stays in Roboto Flex, and sizes stay those of the field.
    pub fn font_family(mut self, family: impl Into<FontFamily>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// Called with the text each time typing, deleting or pasting changes it, and not when the
    /// value is set from code. Given more than once, each is called, in the order given.
    pub fn on_input(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_input = Some(match self.on_input.take() {
            Some(before) => Rc::new(move |text: &str| {
                before(text);
                f(text);
            }),
            None => Rc::new(f),
        });
        self
    }

    /// Called with true when what is typed in gets the focus, and with false when it loses it.
    /// Given more than once, each is called, in the order given.
    pub fn on_focus_change(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_focus = Some(match self.on_focus.take() {
            Some(before) => Rc::new(move |on| {
                before(on);
                f(on);
            }),
            None => Rc::new(f),
        });
        self
    }

    /// What is wrong with what is typed, while `f` says something: the field is in the error
    /// colors then and says it below, in the place of its supporting line, and with no supporting
    /// line the words take no room while there are none. Given more than once, what the first
    /// that says something says.
    pub fn complaint(mut self, f: impl Fn() -> Option<String> + 'static) -> Self {
        self.complaint = Some(match self.complaint.take() {
            Some(before) => Rc::new(move || before().or_else(&f)),
            None => Rc::new(f),
        });
        self
    }

    /// A complaint as [`complaint`](Self::complaint) makes, which waits for what is typed to be
    /// entered: its words and the error colors show once Enter is pressed or the field is left,
    /// and typing puts them away again until the next time. What the field holds before anything
    /// is typed is complained of at once. For what is wrong only until it is typed whole, as "1,"
    /// is on the way to "1,234.50". Among several complaints it has its place as `complaint` has.
    ///
    /// In a field of one row an Enter held with Ctrl, Alt or the logo key enters nothing: it is a
    /// shortcut of what is around the field, a form's Ctrl+Enter, say.
    pub fn complaint_once_entered(mut self, f: impl Fn() -> Option<String> + 'static) -> Self {
        let typing = *self.typing.get_or_insert_with(|| signal(false));
        self.complaint(move || if typing.get() { None } else { f() })
    }
}

/// What a dropdown changes in the field it is made of.
#[derive(Clone, Copy, Default)]
struct Dropdown {
    /// Looks as it does with the focus while this is true: while its menu, which has the focus
    /// then, is open.
    open: Option<Signal<bool>>,
    /// The pointer over it is a hand, not the text cursor, for it is pressed, not typed in.
    pointer: bool,
    /// What it shows ends in "…" when it is too long for the field.
    ellipsis: bool,
}

/// The colors a text field has now.
#[derive(Clone, Copy, PartialEq)]
struct FieldColors {
    line: Color,
    label: Color,
    input: Color,
    side: Color,
    supporting: Color,
    caret: Color,
}

fn field_colors(
    c: &ColorScheme,
    outlined: bool,
    focused: bool,
    error: bool,
    off: bool,
) -> FieldColors {
    let faded = c.on_surface.with_alpha(0.38);
    if off {
        return FieldColors {
            line: if outlined {
                c.on_surface.with_alpha(0.12)
            } else {
                faded
            },
            label: faded,
            input: faded,
            side: faded,
            supporting: faded,
            caret: c.primary,
        };
    }
    let (line, label) = if error {
        (c.error, c.error)
    } else if focused {
        (c.primary, c.primary)
    } else {
        (
            if outlined {
                c.outline
            } else {
                c.on_surface_variant
            },
            c.on_surface_variant,
        )
    };
    FieldColors {
        line,
        label,
        input: c.on_surface,
        side: c.on_surface_variant,
        supporting: if error { c.error } else { c.on_surface_variant },
        caret: if error { c.error } else { c.primary },
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A text field on a filled background, bound to `value`.
pub fn text_field(value: Signal<String>, style: TextFieldStyle) -> Div {
    build(value, style, false, None, Dropdown::default())
}

/// A text field with an outline, bound to `value`.
pub fn outlined_text_field(value: Signal<String>, style: TextFieldStyle) -> Div {
    build(value, style, true, None, Dropdown::default())
}

fn build(
    value: Signal<String>,
    style: TextFieldStyle,
    outlined: bool,
    field_ref: Option<NodeRef>,
    dropdown: Dropdown,
) -> Div {
    crate::ensure_ready();
    let m = Metrics::now();
    // A complaint that waits for what is typed to be entered hears of typing and of the field
    // being left here, and of Enter where it reaches the field, below.
    let style = match style.typing {
        Some(typing) => style
            .on_input(move |_| typing.set(true))
            .on_focus_change(move |on| {
                if !on {
                    typing.set(false);
                }
            }),
        None => style,
    };
    let TextFieldStyle {
        label,
        placeholder,
        supporting,
        leading,
        trailing,
        prefix,
        suffix,
        rows,
        read_only,
        password,
        on_submit,
        error,
        disabled,
        input_ref,
        menu_height: _,
        family,
        on_input,
        on_focus,
        complaint,
        typing,
    } = style;
    // The input always has a ref: a press anywhere on the field gives it the
    // focus (below), as in Compose, not only a press on the text itself.
    let field_ref = field_ref.or(input_ref).unwrap_or_else(node_ref);
    let has_leading = leading.is_some();
    let has_trailing = trailing.is_some();
    let has_label = label.is_some();
    let multiline = rows.is_some();
    let is_error: When = match &complaint {
        Some(wrong) => {
            let (told, wrong) = (when(error), wrong.clone());
            Rc::new(move || told() || wrong().is_some())
        }
        None => when(error),
    };
    let is_off = when(disabled);
    let has_focus = signal(false);
    let focused = move || has_focus.get() || dropdown.open.is_some_and(|open| open.get());
    let empty = move || value.with(|v| v.is_empty());

    let floated = follow(
        move || {
            if focused() || !empty() { 1.0f32 } else { 0.0 }
        },
        fast_spatial(),
    );
    let (color_error, color_off) = (is_error.clone(), is_off.clone());
    let colors = move || {
        field_colors(
            &color_scheme(),
            outlined,
            focused(),
            color_error(),
            color_off(),
        )
    };
    let line_color = {
        let colors = colors.clone();
        follow(move || colors().line, fast_effects())
    };
    let label_color = {
        let colors = colors.clone();
        follow(move || colors().label, fast_effects())
    };
    let thick_off = is_off.clone();
    let thickness = follow(
        move || {
            if focused() && !thick_off() {
                2.0f32
            } else {
                1.0
            }
        },
        fast_spatial(),
    );
    // In the field it stays out of the way until the label has made room.
    let hint = follow(
        move || {
            if !empty() {
                0.0f32
            } else if focused() || !has_label {
                1.0
            } else {
                0.0
            }
        },
        if has_label {
            fast_effects()
        } else {
            slow_effects()
        },
    );
    let affix = follow(
        move || {
            if focused() || !empty() || !has_label {
                1.0f32
            } else {
                0.0
            }
        },
        fast_effects(),
    );

    let start_space = if has_leading {
        m.icon_box + m.icon_pad
    } else {
        m.pad
    };
    let end_space = if has_trailing {
        m.icon_box + m.icon_pad
    } else {
        m.pad
    };
    let height = m.field_height(outlined, has_label);
    let (input_top, input_bottom) = if outlined || !has_label {
        let space = (m.height - m.text.line_height) / 2.0;
        (space, space)
    } else {
        (m.filled.1, m.filled.2)
    };

    let mut input = if let Some(rows) = rows {
        text_area().rows(rows)
    } else {
        text_input()
    };
    input = m.text.apply_family(input, &family);
    let input_off = is_off.clone();
    let input_colors = colors.clone();
    let told = label.clone();
    if password {
        input = input.purpose(ImePurpose::Password);
    }
    if let Some(f) = on_submit {
        input = input.on_submit(move |s| f(s));
    }
    if let Some(f) = on_input {
        input = input.on_input(move |s| f(s));
    }
    let mut input = input
        .value(value)
        .read_only(read_only)
        .access(move |a| match &told {
            Some(label) => a.label(label.clone()),
            None => a,
        })
        .flex_grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .pt(input_top)
        .pb(input_bottom)
        .bg(Color::TRANSPARENT)
        .dyn_style(move |s| {
            let c = input_colors();
            let s = s
                .text_color(c.input)
                .caret_color(c.caret)
                .selection_color(color_scheme().primary.with_alpha(0.4));
            if input_off() {
                s.pointer_events_none()
            } else {
                s
            }
        })
        .on_focus_change(move |on| {
            has_focus.set(on);
            if let Some(f) = &on_focus {
                f(on);
            }
        });
    input = input.node_ref(field_ref);
    if dropdown.pointer {
        input = input.cursor(CursorIcon::Pointer);
    }
    if dropdown.ellipsis {
        input = input.text_ellipsis();
    }

    let row_text = {
        let side = colors.clone();
        let family = family.clone();
        move |line: String| {
            let side = side.clone();
            m.text
                .apply_family(
                    div()
                        .flex_none()
                        .pt(input_top)
                        .pb(input_bottom)
                        .child(text(line)),
                    &family,
                )
                .dyn_style(move |s| {
                    s.text_color(side().side)
                        .opacity(affix.get().clamp(0.0, 1.0))
                })
        }
    };
    let middle = div()
        .relative()
        .flex()
        .flex_row()
        .flex_grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .ml(start_space)
        .mr(end_space)
        .children(prefix.map(|p| row_text.clone()(p).mr(2.0)))
        .child(input)
        .children(suffix.map(|p| row_text(p).ml(2.0)))
        .children(placeholder.map(|line| {
            let side = colors.clone();
            m.text
                .apply_family(
                    div().absolute().left(0.0).top(input_top).child(text(line)),
                    &family,
                )
                .pointer_events_none()
                .dyn_style(move |s| {
                    s.text_color(side().side)
                        .opacity(hint.get().clamp(0.0, 1.0))
                })
        }));

    let label_width = signal(0.0f32);
    let floating = label.map(|line| {
        div()
            .absolute()
            .font_family(FONT_FAMILY)
            .font_weight(FontWeight(400))
            .whitespace_nowrap()
            .pointer_events_none()
            .on_resized(move |w, _| label_width.set(w))
            .dyn_style(move |s| {
                let p = floated.get();
                let (small, small_line) = m.small_label;
                let size = lerp(m.text.size, small, p.clamp(0.0, 1.2));
                let line = lerp(m.text.line_height, small_line, p);
                let start_y = (height - m.text.line_height) / 2.0;
                let end_y = if outlined {
                    -small_line / 2.0
                } else {
                    m.filled.0
                };
                let start_x = start_space;
                let end_x = if outlined { m.pad } else { start_space };
                let y = if multiline {
                    lerp((m.height - m.text.line_height) / 2.0, end_y, p)
                } else {
                    lerp(start_y, end_y, p)
                };
                s.text_size(size)
                    .line_height(LineHeight::Px(line))
                    .letter_spacing(lerp(0.5, 0.4, p))
                    .left(lerp(start_x, end_x, p))
                    .top(y)
                    .text_color(label_color.get())
            })
            .child(text(line))
    });

    let field_off = is_off.clone();
    let press_off = is_off.clone();
    let field = div()
        .relative()
        // The icons, the padding and the outline belong to the field too: a
        // press on them focuses the input instead of taking the focus away.
        .on_pointer_down(move |_| {
            if !press_off() {
                field_ref.focus();
            }
        })
        .flex()
        .flex_row()
        .flex_none()
        .items_stretch()
        .w_full()
        .min_h(height)
        .cursor(if dropdown.pointer {
            CursorIcon::Pointer
        } else {
            CursorIcon::Text
        })
        .dyn_style(move |s| {
            let s = if outlined {
                s.rounded(4.0)
            } else {
                s.rounded_t(4.0)
                    .bg(color_scheme().surface_container_highest)
            };
            if field_off() {
                s.cursor(CursorIcon::Default)
            } else {
                s
            }
        });
    let side_box = |view: View, colors: Rc<dyn Fn() -> FieldColors>, left: bool| {
        let mut slot = div()
            .absolute()
            .top(0.0)
            .bottom(0.0)
            .w(m.icon_box)
            .flex()
            .items_center()
            .justify_center()
            .dyn_style(move |s| s.text_color(colors().side))
            .child(view);
        // A dropdown's arrow has the field's pointer: a hand, or the arrow while it is off.
        if !dropdown.pointer {
            slot = slot.cursor(CursorIcon::Default);
        }
        let style = slot.style_mut();
        if left {
            style.inset_left = Some(Length::Px(m.icon_pad));
        } else {
            style.inset_right = Some(Length::Px(m.icon_pad));
        }
        slot
    };
    let rc_colors: Rc<dyn Fn() -> FieldColors> = Rc::new(colors.clone());
    let field = field
        .child(middle)
        .children(floating)
        .children(leading.map(|v| side_box(v, rc_colors.clone(), true)))
        .children(trailing.map(|v| side_box(v, rc_colors.clone(), false)));
    let field = if outlined {
        field.overlay(move || {
            let p = floated.get().max(0.0);
            let w = label_width.get() * p;
            let (notch_start, notch_end) = if has_label && p > 0.0 {
                (m.pad - 4.0, m.pad + w + 4.0)
            } else {
                (0.0, 0.0)
            };
            OUTLINE.params(OutlineField {
                color: line_color.get(),
                width: thickness.get(),
                radius: 4.0,
                notch_start,
                notch_end,
            })
        })
    } else {
        field.child(
            div()
                .absolute()
                .left(0.0)
                .right(0.0)
                .bottom(0.0)
                .pointer_events_none()
                .dyn_style(move |s| s.h(thickness.get()).bg(line_color.get())),
        )
    };
    let line_colors = colors.clone();
    let says = move |line: Rc<dyn Fn() -> String>| {
        let side = line_colors.clone();
        TextStyle::BODY_SMALL
            .apply(div().px(m.pad).pt(4.0).child(text(move || line())))
            .dyn_style(move |s| s.text_color(side().supporting))
    };
    // A complaint takes the place of the supporting line, and is there only while it says
    // something when the field has none.
    let (below, complaining) = match (supporting, complaint) {
        (supporting, None) => (supporting.map(says), None),
        (Some(line), Some(wrong)) => {
            let either: Rc<dyn Fn() -> String> = Rc::new(move || wrong().unwrap_or_else(|| line()));
            (Some(says(either)), None)
        }
        (None, Some(wrong)) => {
            let shown = wrong.clone();
            let told: Rc<dyn Fn() -> String> = Rc::new(move || wrong().unwrap_or_default());
            let line = show(move || shown().is_some(), move || says(told.clone()));
            (None, Some(line))
        }
    };
    let whole = div()
        .flex()
        .flex_col()
        .flex_none()
        .w(WIDTH)
        .child(field)
        .children(below)
        .children(complaining);
    match typing {
        Some(typing) => whole.on_key_down(move |e| {
            if matches!(e.key, Key::Named(NamedKey::Enter))
                && (multiline || !held_for_a_shortcut(e))
            {
                typing.set(false);
            }
        }),
        None => whole,
    }
}

/// Whether a key is held with Ctrl, Alt or the logo key: an Enter so held is a shortcut of what is
/// around a field of one row, a form's, and that field does with it nothing that it does with an
/// Enter of its own, as an autocomplete field leaves a key held with a modifier alone.
pub(super) fn held_for_a_shortcut(e: &KeyboardEvent) -> bool {
    let m = e.modifiers;
    m.ctrl || m.alt || m.logo
}

/// A text field that opens a menu to choose from: the exposed dropdown menu of Compose. A value
/// too long for the field ends in "…" there; the menu shows it whole.
pub fn dropdown_field(
    value: Signal<String>,
    options: Vec<String>,
    style: TextFieldStyle,
    outlined: bool,
) -> Div {
    let open = signal(false);
    let turn = follow(
        move || if open.get() { 180.0f32 } else { 0.0 },
        fast_spatial(),
    );
    let anchor = node_ref();
    let items: Vec<MenuItem> = options
        .into_iter()
        .map(|option| {
            let shown = option.clone();
            let chosen = option.clone();
            super::menu::menu_item(option)
                .selected_when(move || value.with(|v| *v == shown))
                .on_click(move || {
                    value.set(chosen.clone());
                    open.set(false);
                })
        })
        .collect();
    let mut menu_style = MenuStyle::new().anchor(anchor).match_anchor_width();
    if let Some(height) = style.menu_height {
        menu_style = menu_style.max_height(height);
    }
    if let Some(family) = &style.family {
        menu_style = menu_style.font_family(family.clone());
    }
    let style = TextFieldStyle {
        read_only: true,
        trailing: Some(
            sized_icon(icons::ARROW_DROP_DOWN, Metrics::now().icon)
                .dyn_style(move |s| s.rotate(turn.get()))
                .into_view(),
        ),
        ..style
    };
    let dropdown = Dropdown {
        ellipsis: true,
        ..Dropdown::default()
    };
    build(value, style, outlined, None, dropdown)
        .node_ref(anchor)
        .cursor(CursorIcon::Pointer)
        .on_pointer_down(move |_| open.update(|o| *o = !*o))
        .child(styled_menu(
            move || open.get(),
            move || open.set(false),
            vec![items],
            menu_style,
        ))
}

/// A dropdown over values of any type that can be compared: [`dropdown_field`] with each option a
/// value and what it says. `options` is read again when what it reads changes, and a menu open
/// then goes. The field says what the first option equal to the value says, or `fallback` of the
/// value when none is, and the menu marks that option and opens on it, also when it is opened
/// again while it still fades out. A press of the primary button opens the menu, and so do Down,
/// Enter and Space; a key held down opens it once. The keys then go through it and choose, and
/// when the keys opened it the field has the focus again when it closes. It doesn't open with no
/// options or while disabled. Choosing sets the value, even to what it is. The menu goes 280 high
/// before it scrolls, unless [`TextFieldStyle::menu_max_height`] says otherwise. What the field
/// says ends in "…" when it is too long for it; the menu shows it whole.
pub fn typed_dropdown_field<T: Clone + PartialEq + 'static>(
    value: impl Into<Binding<T>>,
    options: impl Fn() -> Vec<(T, String)> + 'static,
    fallback: impl Fn(&T) -> String + 'static,
    style: TextFieldStyle,
    outlined: bool,
) -> Div {
    let value = value.into();
    let options = memo(move || Rc::new(options()));
    let open = signal(false);
    // The keys opened it, so the field gets the focus back when it closes.
    let keyed = signal(false);
    // The options changed since it opened: what it shows must not come back.
    let stale = signal(false);
    let said = signal(String::new());
    effect(move || {
        let now = value.get();
        let label = options.with(|o| o.iter().find(|(v, _)| *v == now).map(|(_, l)| l.clone()));
        said.set_if_changed(label.unwrap_or_else(|| fallback(&now)));
    });
    let started = Cell::new(false);
    effect(move || {
        options.with(|_| ());
        if started.replace(true) {
            stale.set(true);
            open.set(false);
        }
    });
    let input = style.input_ref.unwrap_or_else(node_ref);
    effect(move || {
        if !open.get() && untrack(|| keyed.get()) {
            keyed.set(false);
            input.focus();
        }
    });
    let off = when(style.disabled.clone());
    let pointer_off = off.clone();
    let can_open = move || !off() && untrack(|| options.with(|o| !o.is_empty()));
    let show = move || {
        stale.set(false);
        open.set(true);
    };
    let turn = follow(
        move || if open.get() { 180.0f32 } else { 0.0 },
        fast_spatial(),
    );
    let anchor = node_ref();
    let groups = move || {
        let options = untrack(|| options.get());
        let items = options.iter().map(|(v, label)| {
            let (shown, chosen) = (v.clone(), v.clone());
            menu_item(label.clone())
                .selected_when(move || value.get() == shown)
                .on_click(move || {
                    value.set(chosen.clone());
                    open.set(false);
                })
        });
        vec![items.collect()]
    };
    let mut menu_style = MenuStyle::new()
        .anchor(anchor)
        .match_anchor_width()
        .max_height(style.menu_height.unwrap_or(MENU_HEIGHT))
        .open_on_selected()
        .stale(stale);
    if let Some(family) = &style.family {
        menu_style = menu_style.font_family(family.clone());
    }
    let style = TextFieldStyle {
        read_only: true,
        input_ref: Some(input),
        trailing: Some(
            sized_icon(icons::ARROW_DROP_DOWN, Metrics::now().icon)
                .dyn_style(move |s| s.rotate(turn.get()))
                .into_view(),
        ),
        ..style
    };
    let dropdown = Dropdown {
        open: Some(open),
        pointer: true,
        ellipsis: true,
    };
    let can_press = can_open.clone();
    build(said, style, outlined, None, dropdown)
        .node_ref(anchor)
        .dyn_style(move |s| {
            s.cursor(if pointer_off() {
                CursorIcon::Default
            } else {
                CursorIcon::Pointer
            })
        })
        .on_pointer_down(move |e| {
            if open.get_untracked() {
                open.set(false);
            } else if e.button == Some(PointerButton::Primary) && can_press() {
                keyed.set(false);
                show();
            }
        })
        .on_key_down(move |e| {
            let opens = matches!(
                e.key,
                Key::Named(NamedKey::ArrowDown | NamedKey::Enter | NamedKey::Space)
            );
            if opens && !e.repeat && !open.get_untracked() && can_open() {
                e.prevent_default();
                keyed.set(true);
                show();
            }
        })
        .child(rebuilt_menu(
            move || open.get(),
            move || open.set(false),
            groups,
            menu_style,
        ))
}
