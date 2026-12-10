//! What the tests of the components share: driving a UI without a window, and looking at what it
//! paints. It uses nothing but the public API.
#![allow(dead_code)]

use anti_webui::core::Ui;
use anti_webui::core::event::{Key, KeyEvent, Modifiers, NamedKey, PointerButton, WindowEvent};
use anti_webui::core::geometry::{PointF, RectI, Scale, SizeI};
use anti_webui::core::platform::{PlatformRequest, PopupParams};
use anti_webui::core::scene::{GlyphRun, Primitive, Quad, Scene, ShaderDraw};
use anti_webui::prelude::*;
use anti_webui_md3e::ColorScheme;
use std::time::{Duration, Instant};

pub const C: ColorScheme = ColorScheme::light();

/// `C` with chosen things filled, drawn on and focused in colors of their own, not Material's.
pub const OWN_SELECTION: ColorScheme = ColorScheme {
    selected_container: rgb(0xff0000),
    on_selected_container: rgb(0x0a0709),
    focus_indicator: rgb(0x00ff00),
    ..ColorScheme::light()
};

pub fn start_ui(view: impl FnOnce() -> Div + 'static) -> Ui {
    let mut ui = Ui::new(view);
    ui.handle_event(WindowEvent::Resized {
        size: SizeI::new(1000, 800),
        scale: Scale::ONE,
    });
    ui.handle_event(WindowEvent::Focused(true));
    ui.update();
    ui
}

pub fn pointer_at(ui: &mut Ui, x: f32, y: f32) {
    ui.handle_event(WindowEvent::PointerMoved {
        position: PointF::new(x, y),
        modifiers: Modifiers::default(),
    });
    ui.update();
}

pub fn pointer(ui: &mut Ui, x: f32, y: f32, pressed: bool) {
    pointer_button(ui, x, y, pressed, PointerButton::Primary);
}

pub fn pointer_button(ui: &mut Ui, x: f32, y: f32, pressed: bool, button: PointerButton) {
    ui.handle_event(WindowEvent::PointerButton {
        position: PointF::new(x, y),
        button,
        pressed,
        modifiers: Modifiers::default(),
        time: 0,
    });
    ui.update();
}

pub fn click(ui: &mut Ui, x: f32, y: f32) {
    pointer_at(ui, x, y);
    pointer(ui, x, y, true);
    pointer(ui, x, y, false);
}

pub fn key(ui: &mut Ui, named: NamedKey) {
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

/// A press of a key held down, after the first: one with `repeat`, then its release.
pub fn key_repeated(ui: &mut Ui, named: NamedKey) {
    for (pressed, repeat) in [(true, true), (false, false)] {
        ui.handle_event(WindowEvent::Key(KeyEvent {
            key: Key::Named(named),
            text: None,
            modifiers: Modifiers::default(),
            pressed,
            repeat,
        }));
    }
    ui.update();
}

/// Plays frames for this many milliseconds, and gives the last.
pub fn run(ui: &mut Ui, milliseconds: u64) -> Scene {
    let start = Instant::now();
    let mut scene = None;
    for t in (0..=milliseconds).step_by(8) {
        let now = start + Duration::from_millis(t);
        ui.animate(now);
        ui.update();
        scene = Some(ui.paint(now));
    }
    scene.expect("a frame")
}

/// Plays frames for this many milliseconds, looking at each.
pub fn watch(ui: &mut Ui, milliseconds: u64, mut f: impl FnMut(&Scene)) {
    let start = Instant::now();
    for t in (0..=milliseconds).step_by(8) {
        let now = start + Duration::from_millis(t);
        ui.animate(now);
        ui.update();
        f(&ui.paint(now));
    }
}

pub fn settle(ui: &mut Ui) -> Scene {
    run(ui, 1500)
}

/// Runs what is waiting for a time, as if it had come.
pub fn wait(ui: &mut Ui, milliseconds: u64) {
    ui.tick(Instant::now() + Duration::from_millis(milliseconds));
    ui.update();
}

pub fn boxes(scene: &Scene) -> Vec<Quad> {
    scene
        .primitives
        .iter()
        .filter_map(|p| match p {
            Primitive::Quad(q) => Some(q.clone()),
            _ => None,
        })
        .collect()
}

/// The boxes of a scene and of the layers in it, which is where what fades or moves is, with where
/// they are in the window.
pub fn all_boxes(scene: &Scene) -> Vec<Quad> {
    let mut all = Vec::new();
    for p in &scene.primitives {
        match p {
            Primitive::Quad(q) => all.push(q.clone()),
            Primitive::Layer(l) => all.extend(all_boxes(&l.content).into_iter().map(|mut q| {
                q.rect = q.rect.translate(l.origin.x, l.origin.y);
                q
            })),
            _ => {}
        }
    }
    all
}

/// The boxes of a color.
pub fn colored(scene: &Scene, color: Color) -> Vec<Quad> {
    boxes(scene)
        .into_iter()
        .filter(|q| q.background == color.snapped())
        .collect()
}

pub fn shaders(scene: &Scene) -> Vec<ShaderDraw> {
    scene
        .primitives
        .iter()
        .filter_map(|p| match p {
            Primitive::Shader(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

/// The colors of the state layers in a scene, premultiplied: the first thing their shader takes.
pub fn layer_colors(scene: &Scene) -> Vec<[f32; 4]> {
    shaders(scene)
        .iter()
        .map(|s| {
            let p = s.paint.params();
            std::array::from_fn(|i| f32::from_ne_bytes(p[4 * i..4 * i + 4].try_into().unwrap()))
        })
        .collect()
}

pub fn glyphs(scene: &Scene) -> Vec<GlyphRun> {
    scene
        .primitives
        .iter()
        .filter_map(|p| match p {
            Primitive::Glyphs(g) => Some(g.clone()),
            _ => None,
        })
        .collect()
}

/// The glyph runs of a scene and of the layers in it, with where they are in the window.
pub fn all_glyphs(scene: &Scene) -> Vec<GlyphRun> {
    let mut all = Vec::new();
    for p in &scene.primitives {
        match p {
            Primitive::Glyphs(g) => all.push(g.clone()),
            Primitive::Layer(l) => all.extend(all_glyphs(&l.content).into_iter().map(|mut g| {
                for glyph in &mut g.glyphs {
                    glyph.x += l.origin.x as f32;
                    glyph.y += l.origin.y as f32;
                }
                g
            })),
            _ => {}
        }
    }
    all
}

/// The length of the font file each run of `letters` glyphs in a scene is drawn from, in the order
/// they are drawn: the runs of labels of that length, and not of icons, which are one glyph.
pub fn fonts_of(scene: &Scene, letters: usize) -> Vec<usize> {
    all_glyphs(scene)
        .iter()
        .filter(|g| g.glyphs.len() == letters)
        .map(|g| g.font.data.data().len())
        .collect()
}

/// How long the file of Roboto Flex is that comes with the crate. A label drawn from a font
/// file of another length is not in Roboto Flex.
pub const ROBOTO_FLEX: usize = include_bytes!("../../fonts/RobotoFlex.ttf").len();

pub fn popups_shown(ui: &mut Ui) -> Vec<PopupParams> {
    ui.update();
    ui.take_requests()
        .into_iter()
        .filter_map(|r| match r {
            PlatformRequest::ShowPopup(p) => Some(p),
            _ => None,
        })
        .collect()
}

/// Where the parts of a checkbox or a radio button that `view` builds, off, are, each as (x, y,
/// width, height) from the corner of the square that takes the pointer: that square, the mark's
/// box or ring, the state layer with the pointer in the middle, and the focus ring.
pub fn choice_parts(view: impl FnOnce() -> Div + 'static) -> [(i32, i32, i32, i32); 4] {
    const AT: i32 = 20;
    let size = signal((0.0f32, 0.0f32));
    let mut ui = start_ui(move || {
        div()
            .flex()
            .items_start()
            .p(AT as f32)
            .child(view().on_resized(move |w, h| size.set((w, h))))
    });
    let from_corner = |r: RectI| (r.x - AT, r.y - AT, r.width, r.height);
    let scene = settle(&mut ui);
    let mark = boxes(&scene)
        .into_iter()
        .find(|q| q.rect.width == 20 && q.border_widths[0] > 0)
        .expect("the mark")
        .rect;
    let (w, h) = size.get();
    pointer_at(&mut ui, AT as f32 + w / 2.0, AT as f32 + h / 2.0);
    let layers = shaders(&settle(&mut ui));
    assert_eq!(layers.len(), 1, "the state layer alone");
    let layer = layers[0].rect;
    pointer_at(&mut ui, 900.0, 700.0);
    key(&mut ui, NamedKey::Tab);
    let ring = all_boxes(&settle(&mut ui))
        .into_iter()
        .find(|q| q.border_color == C.focus_indicator.snapped() && q.border_widths[0] > 0)
        .expect("the focus ring")
        .rect;
    [
        (0, 0, w as i32, h as i32),
        from_corner(mark),
        from_corner(layer),
        from_corner(ring),
    ]
}

/// A screen is at rest: nothing asks for frames.
pub fn assert_at_rest(ui: &mut Ui) {
    settle(ui);
    settle(ui);
    assert!(!ui.animating(), "still asking for frames");
}
