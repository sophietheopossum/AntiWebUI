//! Menus, in the groups and with the shapes that change of Expressive. Sizes, colors and timing are
//! those of Jetpack Compose. See `docs/design/20-md3e-components.md`.

use super::icon::sized_icon;
use super::surface::{
    Corners, Ink, When, elevation_shadows, focus_ring, focus_ring_inside, progress_of, round, when,
};
use crate::color::color_scheme;
use crate::icons::{self, Symbol};
use crate::motion::{fast_effects, fast_spatial};
use crate::typography::TextStyle;
use anti_webui::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What a menu item says and has around that.
#[derive(Clone, Default)]
pub struct MenuItem {
    label: String,
    supporting: Option<String>,
    icon: Option<&'static Symbol>,
    trailing: Option<String>,
    trailing_icon: Option<&'static Symbol>,
    selected: Option<When>,
    disabled: Option<When>,
    on_click: Option<Rc<dyn Fn()>>,
    submenu: Option<Rc<Vec<Vec<MenuItem>>>>,
}

/// An item of a menu.
pub fn menu_item(label: impl Into<String>) -> MenuItem {
    MenuItem {
        label: label.into(),
        ..MenuItem::default()
    }
}

impl MenuItem {
    /// A line below the label.
    pub fn supporting(mut self, text: impl Into<String>) -> Self {
        self.supporting = Some(text.into());
        self
    }

    /// An icon before the label.
    pub fn icon(mut self, symbol: &'static Symbol) -> Self {
        self.icon = Some(symbol);
        self
    }

    /// A short text after the label, like a keyboard shortcut.
    pub fn trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// An icon after the label.
    pub fn trailing_icon(mut self, symbol: &'static Symbol) -> Self {
        self.trailing_icon = Some(symbol);
        self
    }

    /// In the selected colors and shape while `f` returns true. Without an icon, a check grows in
    /// front of the label.
    pub fn selected_when(mut self, f: impl Fn() -> bool + 'static) -> Self {
        self.selected = Some(Rc::new(f));
        self
    }

    /// Doesn't react and looks that way while `f` returns true.
    pub fn disabled_when(mut self, f: impl Fn() -> bool + 'static) -> Self {
        self.disabled = Some(Rc::new(f));
        self
    }

    /// What it does.
    pub fn on_click(mut self, f: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Opens a menu of `groups` beside it instead of doing something: when it is clicked, when the
    /// pointer rests on it, and with Right; Left goes back. It is in the selected colors and shape
    /// while that menu is open, and has an arrow after the label unless it has another icon there.
    pub fn submenu(mut self, groups: Vec<Vec<MenuItem>>) -> Self {
        self.submenu = Some(Rc::new(groups));
        self
    }
}

/// A menu that hangs from what it is a child of, or from `anchor` of [`MenuStyle`]. It closes when
/// `open` says so, which `on_dismiss` is the place to change: that runs for a press outside of it
/// and for Escape.
pub fn menu(
    open: impl Fn() -> bool + 'static,
    on_dismiss: impl Fn() + 'static,
    groups: Vec<Vec<MenuItem>>,
) -> Show {
    styled_menu(open, on_dismiss, groups, MenuStyle::default())
}

/// How a menu looks and where it goes.
#[derive(Clone, Default)]
pub struct MenuStyle {
    vibrant: bool,
    placement: Placement,
    anchor: Option<NodeRef>,
    at: Option<Signal<Option<RectI>>>,
    match_width: bool,
    max_height: Option<f32>,
    on_selected: bool,
    stale: Option<Signal<bool>>,
    family: Option<FontFamily>,
}

impl MenuStyle {
    pub fn new() -> Self {
        Self::default()
    }

    /// In a stronger color.
    pub fn vibrant(mut self) -> Self {
        self.vibrant = true;
        self
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    pub fn anchor(mut self, anchor: NodeRef) -> Self {
        self.anchor = Some(anchor);
        self
    }

    /// Hangs from the rectangle in `at` as it is when the menu opens, in window physical pixels,
    /// rather than from what it is a child of or from `anchor`: where the pointer was pressed,
    /// for a context menu.
    pub fn at(mut self, at: Signal<Option<RectI>>) -> Self {
        self.at = Some(at);
        self
    }

    /// At least as wide as what it hangs from. Where that is `anchor` and it is wider than an item
    /// can be, the items are as wide as the menu.
    pub fn match_anchor_width(mut self) -> Self {
        self.match_width = true;
        self
    }

    /// The most each group is high, in logical pixels: the items of a taller group scroll inside
    /// it, and the item the keys are on is kept in view. A group also gets shorter, and scrolls,
    /// where the screen has less room than it needs, for the platform makes a menu shorter rather
    /// than let it leave the screen. Without it a group is as high as its items.
    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }

    /// Opens with its first selected item lit, as the pointer lights an item, and in view, so that
    /// the keys go on from there: for a menu of choices, like a dropdown's. Opened again while it
    /// still fades out, it lights the item that is selected then.
    pub fn open_on_selected(mut self) -> Self {
        self.on_selected = true;
        self
    }

    /// The family of what the items say, instead of Roboto Flex: monospace for values that line
    /// up with others, say. Sizes and weights stay those of the menu.
    pub fn font_family(mut self, family: impl Into<FontFamily>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// Goes at once instead of fading out while `stale` is true: for items that are out of date
    /// and must not come back if it opens again before it has faded.
    pub(super) fn stale(mut self, stale: Signal<bool>) -> Self {
        self.stale = Some(stale);
        self
    }
}

/// The most an item is wide, unless the menu is as wide as a wider anchor.
const ITEM_WIDTH: f32 = 280.0;

/// What the groups of a menu are built with. Submenus have the same, but for `widen`.
#[derive(Clone)]
struct Look {
    vibrant: bool,
    /// The anchor whose width, less the room beside the items, they may have when it is more than
    /// [`ITEM_WIDTH`].
    widen: Option<NodeRef>,
    /// The most an item is wide this time it is open.
    item_width: f32,
    max_height: Option<f32>,
    on_selected: bool,
    stale: Option<Signal<bool>>,
    family: Option<FontFamily>,
}

/// The behavior is the standard menu's (`menu_with`): the keys go through the items past the
/// disabled ones, and choosing one closes the menu.
pub fn styled_menu(
    open: impl Fn() -> bool + 'static,
    on_dismiss: impl Fn() + 'static,
    groups: Vec<Vec<MenuItem>>,
    style: MenuStyle,
) -> Show {
    rebuilt_menu(open, on_dismiss, move || groups.clone(), style)
}

/// [`styled_menu`] with the groups that `groups` makes each time it opens.
pub(super) fn rebuilt_menu(
    open: impl Fn() -> bool + 'static,
    on_dismiss: impl Fn() + 'static,
    groups: impl Fn() -> Vec<Vec<MenuItem>> + 'static,
    style: MenuStyle,
) -> Show {
    crate::ensure_ready();
    let origin = match style.placement {
        Placement::BelowStart | Placement::RightStart => (0.0, 0.0),
        Placement::BelowEnd | Placement::LeftStart => (1.0, 0.0),
        Placement::AboveStart => (0.0, 1.0),
        Placement::AboveEnd => (1.0, 1.0),
        Placement::BelowCenter => (0.5, 0.0),
        Placement::AboveCenter => (0.5, 1.0),
    };
    let mut options = MenuOptions::new()
        .placement(style.placement)
        .gap(4)
        .not_modal();
    if let Some(anchor) = style.anchor {
        options = options.anchor(anchor);
    }
    if let Some(at) = style.at {
        options = options.at(at);
    }
    if style.match_width {
        options = options.match_anchor_width();
    }
    let look = Look {
        vibrant: style.vibrant,
        widen: style.anchor.filter(|_| style.match_width),
        item_width: ITEM_WIDTH,
        max_height: style.max_height,
        on_selected: style.on_selected,
        stale: style.stale,
        family: style.family,
    };
    menu_with(open, on_dismiss, options, move |m| {
        body(m, groups, look, origin)
    })
}

/// The sizes of a menu of a density. An autocomplete field's list has them too.
#[derive(Clone, Copy)]
pub(super) struct Metrics {
    pub(super) item_height: f32,
    pub(super) item_pad: f32,
    icon: f32,
    pub(super) label: TextStyle,
    /// The outer and inner corners of a group, and of an item.
    pub(super) group_corners: (f32, f32),
    pub(super) item_corners: (f32, f32),
}

impl Metrics {
    pub(super) fn now() -> Self {
        if crate::density::compact() {
            Metrics {
                item_height: 32.0,
                item_pad: 12.0,
                icon: 18.0,
                label: TextStyle::COMPACT_LABEL,
                group_corners: (10.0, 6.0),
                item_corners: (8.0, 3.0),
            }
        } else {
            Metrics {
                item_height: 44.0,
                item_pad: 12.0,
                icon: 20.0,
                label: TextStyle::LABEL_LARGE,
                group_corners: (16.0, 8.0),
                item_corners: (12.0, 4.0),
            }
        }
    }
}

/// What builds the groups of a menu or a submenu each time it opens, growing from `origin`.
fn body(
    m: MenuState,
    groups: impl Fn() -> Vec<Vec<MenuItem>> + 'static,
    look: Look,
    origin: (f32, f32),
) -> impl Fn() -> Div + 'static {
    let fade = follow(move || if m.open() { 1.0f32 } else { 0.0 }, fast_effects());
    let size = follow(move || if m.open() { 1.0f32 } else { 0.8 }, fast_spatial());
    let stale = look.stale;
    let held = move || fade.get() > 0.0 && !stale.is_some_and(|s| s.get());
    m.hold_while(held);
    // The selected items of what is shown, if it opens on what is selected.
    let choices: Choices = Rc::default();
    if look.on_selected {
        // Opened again while it is held, it is not built again, so it lights here what is
        // selected now.
        let choices = choices.clone();
        effect(move || {
            if m.open() && untrack(held) {
                light_selected(m, &choices);
            }
        });
    }
    move || {
        let groups = groups();
        let count = groups.len();
        let next = Rc::new(Cell::new(0usize));
        choices.borrow_mut().clear();
        // The anchor has been laid out by the time the menu opens.
        let look = Look {
            item_width: look
                .widen
                .and_then(|a| a.logical_rect())
                .map_or(ITEM_WIDTH, |r| (r.width - 8.0).max(ITEM_WIDTH)),
            ..look.clone()
        };
        let mut node = div()
            .flex()
            .flex_col()
            .gap(2.0)
            .transform_origin(origin.0, origin.1)
            .dyn_style(move |s| s.opacity(fade.get().clamp(0.0, 1.0)).scale(size.get()))
            .children(
                groups
                    .into_iter()
                    .enumerate()
                    .map(|(i, items)| {
                        group(
                            m,
                            i,
                            count,
                            items,
                            look.clone(),
                            next.clone(),
                            choices.clone(),
                        )
                    })
                    .collect::<Vec<_>>(),
            );
        if look.max_height.is_some() {
            // It gets shorter with the room the platform gives.
            node = node.min_h(0.0);
        }
        light_selected(m, &choices);
        node
    }
}

/// The items a menu that opens on what is selected may open on, by number, with what says
/// whether each is selected.
type Choices = Rc<RefCell<Vec<(usize, When)>>>;

/// Lights the first of `choices` that is selected now, if one is.
fn light_selected(m: MenuState, choices: &Choices) {
    let selected = untrack(|| {
        choices
            .borrow()
            .iter()
            .find(|(_, f)| f())
            .map(|&(at, _)| at)
    });
    if let Some(at) = selected {
        m.light(at);
    }
}

/// The corners of a group by its place among the groups, or of an item by its place in the group.
pub(super) fn place_corners(i: usize, count: usize, outer: f32, inner: f32) -> Corners {
    if count <= 1 {
        round(outer)
    } else if i == 0 {
        [outer, outer, inner, inner]
    } else if i + 1 == count {
        [inner, inner, outer, outer]
    } else {
        round(inner)
    }
}

/// The items of a group, numbered from `next`. Those that can be selected go in `choices`, if
/// the menu opens on what is selected.
fn group(
    m: MenuState,
    i: usize,
    count: usize,
    items: Vec<MenuItem>,
    look: Look,
    next: Rc<Cell<usize>>,
    choices: Choices,
) -> Div {
    let vibrant = look.vibrant;
    let sizes = Metrics::now();
    let (outer, inner) = sizes.group_corners;
    let [a, b, c, d] = if count <= 1 {
        round(outer)
    } else {
        place_corners(i, count, outer, inner)
    };
    let total = items.len();
    let mut node = div()
        .flex()
        .flex_col()
        .gap(2.0)
        .py(2.0)
        .min_w(112.0)
        .shadows(elevation_shadows(2.0))
        .dyn_style(move |s| {
            let k = color_scheme();
            s.bg(if vibrant {
                k.tertiary_container
            } else {
                k.surface_container_low
            })
        })
        .children(
            items
                .into_iter()
                .enumerate()
                .map(|(j, item)| {
                    let at = next.get();
                    next.set(at + 1);
                    if look.on_selected
                        && item.submenu.is_none()
                        && let Some(f) = &item.selected
                    {
                        choices.borrow_mut().push((at, f.clone()));
                    }
                    let (outer, inner) = sizes.item_corners;
                    let corners = place_corners(j, total, outer, inner);
                    item_view(m, item, corners, look.clone(), at)
                })
                .collect::<Vec<_>>(),
        );
    if let Some(height) = look.max_height {
        node = node
            .max_h(height)
            .min_h(0.0)
            .overflow_y_scroll()
            // Made shorter by the platform, it brings the lit item back into view.
            .on_resized(move |_, _| {
                if let Some(lit) = untrack(|| m.lit()) {
                    m.light(lit);
                }
            });
    }
    let style = node.style_mut();
    style.radius_top_left = Some(a);
    style.radius_top_right = Some(b);
    style.radius_bottom_right = Some(c);
    style.radius_bottom_left = Some(d);
    node
}

fn item_view(m: MenuState, item: MenuItem, corners: Corners, look: Look, at: usize) -> Div {
    let vibrant = look.vibrant;
    // In a group that scrolls, a ring outside of the item would be cut at the group's edges.
    let ring_inside = look.max_height.is_some();
    let MenuItem {
        label,
        supporting,
        icon,
        trailing,
        trailing_icon,
        selected,
        disabled,
        on_click,
        submenu,
    } = item;
    let size = Metrics::now();
    let selects = selected.is_some();
    // A row that opens a submenu is selected while it is open, and never has a check.
    let opens = submenu.is_some() && disabled.is_none();
    let selected: Option<When> = if submenu.is_some() {
        Some(Rc::new(move || m.is_open(at)))
    } else {
        selected
    };
    let trailing_icon = trailing_icon.or(submenu.as_ref().map(|_| icons::ARROW_RIGHT));
    let can_be_off = disabled.is_some();
    let is_on = when(selected);
    let is_off = when(disabled);
    let (on, off) = (is_on.clone(), is_off.clone());
    let background = follow(
        move || {
            let c = color_scheme();
            match (vibrant, on() && !off()) {
                (false, false) => c.surface_container_low,
                (false, true) => c.tertiary_container,
                (true, false) => c.tertiary_container,
                (true, true) => c.tertiary,
            }
        },
        fast_effects(),
    );
    let (on, off) = (is_on.clone(), is_off.clone());
    let content = move || {
        let c = color_scheme();
        if off() {
            let base = if vibrant {
                c.on_tertiary_container
            } else {
                c.on_surface
            };
            (base.with_alpha(0.38), base.with_alpha(0.38))
        } else {
            match (vibrant, on()) {
                (false, false) => (c.on_surface, c.on_surface_variant),
                (false, true) => (c.on_tertiary_container, c.on_tertiary_container),
                (true, false) => (c.on_tertiary_container, c.on_tertiary_container),
                (true, true) => (c.on_tertiary, c.on_tertiary),
            }
        }
    };
    let main = content.clone();
    let side = content.clone();
    let layer = content;
    let shape_on = is_on.clone();
    let wanted = move || {
        if shape_on() {
            round(size.item_corners.0)
        } else {
            corners
        }
    };
    let first = untrack(&wanted);
    let radii = first.map(animated);
    let last = Cell::new(first);
    effect(move || {
        let now = wanted();
        if last.replace(now) != now {
            untrack(|| {
                for (corner, to) in radii.iter().zip(now) {
                    corner.spring_to(to, fast_spatial());
                }
            });
        }
    });
    // No hover under a pointer that rests where the menu opened, as no row is lit there.
    let ink = Ink::new_gated(
        move |_| layer().0,
        is_off.clone(),
        Rc::new(move || m.pointer_moved()),
    );
    // The menu has the focus; the item the keys are on shows it.
    let focused = ink.focused;
    effect(move || focused.set(m.is_lit(at) && m.keyed()));

    let lead = match icon {
        Some(symbol) => Some(
            sized_icon(symbol, size.icon)
                .mr(8.0)
                .dyn_style(move |s| s.text_color(side().1)),
        ),
        // The check grows from nothing.
        None if selects => {
            let t = progress_of(is_on.clone(), fast_spatial());
            let fade = progress_of(is_on.clone(), fast_effects());
            let color = side;
            Some(
                div()
                    .flex_none()
                    .h(size.icon)
                    .overflow_hidden()
                    .dyn_style(move |s| {
                        let v = t.get().max(0.0);
                        s.w(size.icon * v)
                            .mr(8.0 * v)
                            .opacity(fade.get().clamp(0.0, 1.0))
                            .text_color(color().1)
                    })
                    .child(sized_icon(icons::CHECK, size.icon)),
            )
        }
        None => None,
    };
    let root_off = is_off.clone();
    let mut choice = MenuChoice::new(move || {
        if let Some(run) = &on_click {
            run();
        }
    });
    if can_be_off {
        let off = is_off.clone();
        choice = choice.disabled_when(move || off());
    }
    let node = ink.paint(
        ink.listen(
            div()
                .flex()
                .flex_row()
                .items_center()
                .mx(4.0)
                .min_h(size.item_height)
                .max_w(look.item_width)
                .px(size.item_pad)
                .py(if supporting.is_some() { 6.0 } else { 0.0 })
                .select_none()
                .dyn_style(move |s| {
                    let [a, b, c, d] = radii.map(|r| r.get());
                    let mut s = s
                        .bg(background.get())
                        .text_color(main().0)
                        .cursor(if root_off() {
                            CursorIcon::Default
                        } else {
                            CursorIcon::Pointer
                        });
                    s.radius_top_left = Some(a);
                    s.radius_top_right = Some(b);
                    s.radius_bottom_right = Some(c);
                    s.radius_bottom_left = Some(d);
                    if ring_inside {
                        focus_ring_inside(s, focused.get(), &color_scheme())
                    } else {
                        focus_ring(s, focused.get(), &color_scheme())
                    }
                })
                .children(lead)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_grow(1.0)
                        .child(
                            size.label
                                .apply_family(div().child(text(label)), &look.family),
                        )
                        .children(supporting.map(|line| {
                            TextStyle::BODY_MEDIUM
                                .apply_family(div().child(text(line)), &look.family)
                        })),
                )
                .children(trailing.map(|line| {
                    size.label
                        .apply_family(div().ml(12.0).child(text(line)), &look.family)
                }))
                .children(trailing_icon.map(|symbol| sized_icon(symbol, size.icon).ml(8.0))),
        ),
    );
    match submenu {
        Some(groups) if opens => m.submenu(at, node, move |child| {
            let look = Look {
                widen: None,
                ..look
            };
            body(child, move || (*groups).clone(), look, (0.0, 0.0))
        }),
        _ => m.item(at, node, choice),
    }
}
