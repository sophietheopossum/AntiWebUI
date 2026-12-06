//! Offscreen rendering for snapshot tests and screenshots.
//!
//! A picture of how a window looks is taken at rest, once what moves by itself has stopped, with
//! [`render_rgba`], [`render_settled_rgba`] (events fed to it first) or [`render_with_popups_rgba`]
//! (its popups drawn too), and a picture of a chosen point of an animation with
//! [`render_driven_rgba`], whose `drive` runs the frames that reach it.

use anti_webui_core::Ui;
use anti_webui_core::event::WindowEvent;
use anti_webui_core::geometry::{Affine, PointI, RectI, Scale, SizeI};
use anti_webui_core::platform::{Placement, PlatformRequest, PopupParams};
use anti_webui_core::scene::{Clip, Layer, Primitive};
use anti_webui_core::view::IntoView;
use anti_webui_wgpu::{Gpu, Renderer};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Renders `view` at the given physical size and scale and returns RGBA8 pixels: the window at
/// rest, as [`render_settled_rgba`] draws it.
pub fn render_rgba<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    render_settled_rgba(width, height, scale, view, |_| {})
}

/// Renders `view` once `drive` has fed events to the UI, painted at the instant `drive` leaves it:
/// a moment, for a picture taken at a chosen point of an animation, which `drive` reaches by
/// running frames itself ([`Ui::animate`]). Nothing moves on after it but for a second of frames
/// when the window shows pictures, for what they bring along as they arrive, like fading in.
pub fn render_driven_rgba<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
    drive: impl FnOnce(&mut Ui),
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (gpu, mut renderer, mut ui) = opened(width, height, scale, view, drive)?;
    let mut now = Instant::now();
    if ui.wait_for_images(PICTURES_AT_MOST) {
        // What pictures bring along when they arrive, like fading in, is part of how they look.
        for _ in 0..60 {
            now += FRAME;
            ui.animate(now);
            ui.update();
            ui.paint(now);
        }
    }
    ui.update();
    let scene = ui.paint(now);
    Ok(gpu.render_to_rgba(&mut renderer, &scene))
}

/// The longest [`render_settled_rgba`] waits for a window to come to rest: this much time in
/// frames, which are worked out as fast as they can be.
pub const SETTLING_AT_MOST: Duration = Duration::from_secs(10);

/// How far apart the frames the renders here run are.
const FRAME: Duration = Duration::from_millis(16);

/// The longest a render waits for the pictures it shows: once they are first asked for, and again
/// in all for those that come into view as the window comes to rest.
const PICTURES_AT_MOST: Duration = Duration::from_secs(30);

/// Like [`render_driven_rgba`], with the window at rest: a picture of it as it is seen once what
/// moves by itself has stopped, where the first frame would catch an indicator on its way to its
/// place, say. After `drive`, and once the pictures are in as [`render_driven_rgba`] waits for
/// them, frames 16 ms apart are run for as long as [`Ui::animating`] says something moves, and the
/// picture is painted at the instant of the last one. Pictures that came into view as it moved are
/// then waited for, and what they bring along as they arrive is run in the same way, all within
/// [`SETTLING_AT_MOST`] of frames.
///
/// What moves, as [`Ui::animating`] has it: a value that moves by itself (by a spring or over a
/// time) and whatever else asks for a frame, a transition of style, a node that comes, goes or
/// moves in a list, a fling or a scroll held at an edge, a translation that stopped between pixels
/// (one more frame puts it on whole ones), and pictures that have just arrived. Timers and the
/// frames of moving pictures and videos are not run, and a focused field's caret is drawn as it
/// blinks at that instant, so it can be off. What never stops, a spinner say, is given
/// [`SETTLING_AT_MOST`] of frames, and the picture shows it where it is then.
pub fn render_settled_rgba<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
    drive: impl FnOnce(&mut Ui),
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (gpu, mut renderer, mut ui) = opened(width, height, scale, view, drive)?;
    ui.wait_for_images(PICTURES_AT_MOST);
    let now = settle(&mut ui, Instant::now(), |_| false);
    ui.update();
    let scene = ui.paint(now);
    Ok(gpu.render_to_rgba(&mut renderer, &scene))
}

/// What a render draws with, and the window of `view`, `width` by `height` physical pixels at
/// `scale`: focused, laid out, and with `drive` done.
fn opened<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
    drive: impl FnOnce(&mut Ui),
) -> Result<(Gpu, Renderer, Ui), Box<dyn std::error::Error>> {
    let gpu = Gpu::headless()?;
    let renderer = Renderer::new(
        &gpu.device,
        anti_webui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
    );
    let mut ui = Ui::new(view);
    ui.handle_event(WindowEvent::Resized {
        size: SizeI::new(width as i32, height as i32),
        scale: Scale::from_f64(scale),
    });
    ui.handle_event(WindowEvent::Focused(true));
    ui.update();
    drive(&mut ui);
    ui.update();
    Ok((gpu, renderer, ui))
}

/// Runs frames [`FRAME`] apart from `start` for as long as something moves, for
/// [`SETTLING_AT_MOST`] at most, and returns the instant of the last one: `start` when nothing
/// moves. `show` is given the window before each frame is painted, to show the popups it asks for,
/// say, and says whether it answered anything: an answer counts as something moving, so a popup
/// asked for only once its parent has been placed gets its frames too. Once nothing moves, or at
/// the bound, the pictures that came into view are waited for, and while the bound is not
/// reached, what they bring along that moves is run as the rest was.
fn settle(ui: &mut Ui, start: Instant, mut show: impl FnMut(&mut Ui) -> bool) -> Instant {
    let end = start + SETTLING_AT_MOST;
    let pictures_by = Instant::now() + PICTURES_AT_MOST;
    let mut now = start;
    loop {
        let answered = show(ui);
        ui.update();
        // Painting is what finds a translation between pixels, and what asks for the pixels of the
        // pictures in view.
        ui.paint(now);
        if !((answered || ui.animating()) && now < end) {
            ui.wait_for_images(pictures_by.saturating_duration_since(Instant::now()));
            // What the last update asked for, a popup on a popup that has just been placed say, is
            // answered here, and is as much a reason for another frame as something moving.
            let answered = show(ui);
            if now >= end || !(answered || ui.animating()) {
                return now;
            }
        }
        now += FRAME;
        ui.animate(now);
        ui.update();
    }
}

/// Like [`render_settled_rgba`], with the popups that are open once the window is at rest, a menu
/// say, drawn over it, open and still: each where its placement puts it beside its anchor and at
/// the size it asks for, as a platform with room for it would. Nothing moves a popup that does not
/// fit, so the picture needs room for it. A popup shows only if `drive` leaves its request to show
/// it, that is, does not call [`Ui::take_requests`] after it opened.
pub fn render_with_popups_rgba<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
    drive: impl FnOnce(&mut Ui),
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let (gpu, mut renderer, mut ui) = opened(width, height, scale, view, drive)?;
    let scale = Scale::from_f64(scale);
    ui.wait_for_images(PICTURES_AT_MOST);
    let mut placed = Vec::new();
    let now = settle(&mut ui, Instant::now(), |ui| {
        let mut answered = false;
        for request in ui.take_requests() {
            if let PlatformRequest::ShowPopup(p) | PlatformRequest::UpdatePopup(p) = request {
                let origin = place(&p, scale);
                placed.retain(|(id, _)| *id != p.id);
                placed.push((p.id, origin));
                let (id, size) = (p.id, p.wanted);
                ui.handle_event(WindowEvent::PopupConfigured { id, origin, size });
                answered = true;
            }
        }
        answered
    });
    ui.update();
    let frame = ui.paint_frame(now);
    let mut scene = frame.window;
    for (id, content) in frame.popups {
        let Some(&(_, origin)) = placed.iter().find(|(placed, _)| *placed == id) else {
            continue;
        };
        // A popup's surface shows nothing past its own buffer.
        let bounds = RectI::new(0, 0, content.width as i32, content.height as i32);
        scene.primitives.push(Primitive::Layer(Layer {
            key: u64::MAX - id.0,
            clip: Clip::NONE,
            origin,
            transform: Affine::IDENTITY,
            bounds,
            opacity: 1.0,
            content: Arc::new(content),
            filter: None,
        }));
    }
    Ok(gpu.render_to_rgba(&mut renderer, &scene))
}

/// Where a platform with room for it puts the surface of popup `p`, in window physical pixels.
fn place(p: &PopupParams, scale: Scale) -> PointI {
    let px = |v: i32| scale.px(v as f32);
    if let Some(at) = p.position {
        return PointI::new(px(at.x), px(at.y));
    }
    let (a, gap, w, h) = (p.anchor, px(p.gap), px(p.wanted.width), px(p.wanted.height));
    let (x, y) = match p.placement {
        Placement::BelowStart => (a.x, a.bottom() + gap),
        Placement::BelowEnd => (a.right() - w, a.bottom() + gap),
        Placement::BelowCenter => (a.x + (a.width - w) / 2, a.bottom() + gap),
        Placement::AboveStart => (a.x, a.y - gap - h),
        Placement::AboveEnd => (a.right() - w, a.y - gap - h),
        Placement::AboveCenter => (a.x + (a.width - w) / 2, a.y - gap - h),
        Placement::RightStart => (a.right() + gap, a.y),
        Placement::LeftStart => (a.x - gap - w, a.y),
    };
    PointI::new(x - px(p.geometry.x), y - px(p.geometry.y))
}

/// Makes RGBA8 pixels, row by row with straight alpha, into the bytes of a PNG file. What comes back
/// is the whole file: every error is returned, the one writing its end too.
pub fn encode_png(
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    // A writer that is dropped instead writes the end of the file then, and loses what went wrong.
    writer.finish()?;
    Ok(bytes)
}

/// Writes RGBA8 pixels as a PNG file. An error writing any of it is returned, a full disk's too.
/// The file is written in place and not synced: a program that must never leave half a file under
/// the name writes [`encode_png`]'s bytes to another name, syncs them and renames that.
pub fn write_png(
    path: impl AsRef<Path>,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = encode_png(width, height, rgba)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Renders `view` into a PNG file: the window at rest, as [`render_rgba`] draws it.
pub fn render_png<V: IntoView>(
    path: impl AsRef<Path>,
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
) -> Result<(), Box<dyn std::error::Error>> {
    let pixels = render_rgba(width, height, scale, view)?;
    write_png(path, width, height, &pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The last chunk of every PNG file: IEND, with no data and its CRC.
    const IEND: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];

    /// Taken by every test here that renders on the GPU, so no two draw at once. In Mesa's software
    /// GL (`WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1`) every device made from the one headless
    /// adapter draws in that adapter's GL context (wgpu-hal's gles backend), and a picture drawn
    /// while another was drawn came out white.
    static GPU: Mutex<()> = Mutex::new(());

    fn pixels(width: u32, height: u32) -> Vec<u8> {
        (0..width * height * 4)
            .map(|i| (i * 37 % 256) as u8)
            .collect()
    }

    #[test]
    fn an_encoded_png_is_whole_and_holds_the_pixels() {
        let rgba = pixels(5, 3);
        let bytes = encode_png(5, 3, &rgba).unwrap();
        assert!(bytes.ends_with(&IEND));
        let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .unwrap();
        let mut out = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut out).unwrap();
        assert_eq!((info.width, info.height), (5, 3));
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(&out[..info.buffer_size()], &rgba[..]);
    }

    #[test]
    fn pixels_that_are_too_few_are_an_error() {
        assert!(encode_png(2, 2, &[0; 15]).is_err());
    }

    /// Every write to /dev/full fails as on a full disk. The file used to be finished when its
    /// writer was dropped, which threw that error away and said it was written.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_is_an_error() {
        let err = write_png("/dev/full", 4, 4, &pixels(4, 4)).unwrap_err();
        let io = err.downcast_ref::<std::io::Error>().expect("an io::Error");
        assert_eq!(io.kind(), std::io::ErrorKind::StorageFull);
    }

    fn px(p: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * width + x) * 4) as usize;
        [p[i], p[i + 1], p[i + 2], p[i + 3]]
    }

    /// A popup with two rows, red and blue, 4 below a box of 100 by 50 at the window's corner.
    fn a_box_with_a_popup() -> impl anti_webui_core::view::IntoView {
        use anti_webui_core::prelude::*;
        div().w(200.0).h(160.0).bg(rgb(0x000000)).child(
            div().w(100.0).h(50.0).child(
                popup()
                    .placement(Placement::BelowStart)
                    .gap(4)
                    .child(div().w(100.0).h(20.0).bg(rgb(0xff0000)))
                    .child(div().w(100.0).h(20.0).bg(rgb(0x0000ff))),
            ),
        )
    }

    /// At 1.5 the box is 150 by 75 pixels and the gap 6, so the rows are 30 high from y 81 and
    /// 111, 150 wide. Skipped when no GPU adapter is available, as the renderer's tests are.
    #[test]
    fn the_open_popups_are_in_the_picture_beside_their_anchor() {
        let _gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
        let (w, h) = (300, 240);
        let with = match render_with_popups_rgba(w, h, 1.5, a_box_with_a_popup, |_| {}) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipping: {e}");
                return;
            }
        };
        const RED: [u8; 4] = [255, 0, 0, 255];
        const BLUE: [u8; 4] = [0, 0, 255, 255];
        const BLACK: [u8; 4] = [0, 0, 0, 255];
        assert_eq!(px(&with, w, 75, 37), BLACK, "the anchor");
        assert_eq!(px(&with, w, 1, 82), RED, "the first row's top left");
        assert_eq!(px(&with, w, 148, 109), RED, "the first row's bottom right");
        assert_eq!(px(&with, w, 75, 126), BLUE, "the second row");
        assert_eq!(px(&with, w, 75, 79), BLACK, "the gap");
        assert_eq!(px(&with, w, 75, 142), BLACK, "under the popup");
        assert_eq!(px(&with, w, 152, 96), BLACK, "beside the popup");
        // Without popups the same view has nothing there.
        let without = render_driven_rgba(w, h, 1.5, a_box_with_a_popup, |_| {}).unwrap();
        assert_eq!(px(&without, w, 75, 96), BLACK);
        assert_eq!(px(&without, w, 75, 126), BLACK);
    }

    /// A bar 10 wide that sets out at its first layout to be 100 wide, over 3 s: longer than the
    /// second of frames [`render_driven_rgba`] gives what comes with pictures.
    fn a_bar_that_grows_once_laid_out() -> impl IntoView {
        use anti_webui_core::prelude::*;
        let width = animated(10.0_f32);
        div()
            .w(200.0)
            .h(40.0)
            .bg(rgb(0x000000))
            .on_resized(move |_, _| width.to(100.0, Transition::ms(3000)))
            .child(
                div()
                    .h(20.0)
                    .bg(rgb(0xff0000))
                    .dyn_style(move |s| s.w(width.get())),
            )
    }

    /// A bar that grows 20 a second from when it is made, up to 150, by a clock that asks for a
    /// frame for ever.
    fn a_bar_that_grows_for_ever() -> impl IntoView {
        use anti_webui_core::prelude::*;
        let time = clock();
        div().w(200.0).h(40.0).bg(rgb(0x000000)).child(
            div()
                .h(20.0)
                .bg(rgb(0xff0000))
                .dyn_style(move |s| s.w((time.get() * 20.0).min(150.0))),
        )
    }

    /// The bar of [`a_bar_that_grows_once_laid_out`], and once it has stopped, a picture of 20 by
    /// 20 beside it: one that comes into view in the last frame.
    fn a_picture_once_the_bar_has_stopped() -> impl IntoView {
        use anti_webui_core::prelude::*;
        let width = animated(10.0_f32);
        let file: Arc<[u8]> = encode_png(2, 2, &[0_u8, 0, 255, 255].repeat(4))
            .unwrap()
            .into();
        div()
            .w(200.0)
            .h(40.0)
            .flex()
            .bg(rgb(0x000000))
            .on_resized(move |_, _| width.to(100.0, Transition::ms(3000)))
            .child(
                div()
                    .h(20.0)
                    .bg(rgb(0xff0000))
                    .dyn_style(move |s| s.w(width.get())),
            )
            .child(show(
                move || width.get() >= 100.0,
                move || img(file.clone()).w(20.0).h(20.0),
            ))
    }

    /// `view` on a `Ui` with no GPU, laid out at 200 by 40 as the renders here lay it out.
    fn laid_out<V: IntoView>(view: impl FnOnce() -> V) -> Ui {
        let mut ui = Ui::new(view);
        ui.handle_event(WindowEvent::Resized {
            size: SizeI::new(200, 40),
            scale: Scale::from_f64(1.0),
        });
        ui.handle_event(WindowEvent::Focused(true));
        ui.update();
        ui
    }

    /// How wide the red boxes of a frame are.
    fn red_widths(ui: &mut Ui, now: Instant) -> Vec<i32> {
        ui.update();
        let red = anti_webui_core::style::rgb(0xff0000);
        ui.paint(now)
            .primitives
            .iter()
            .filter_map(|p| match p {
                Primitive::Quad(q) if q.background == red => Some(q.rect.width),
                _ => None,
            })
            .collect()
    }

    /// How many pictures a frame draws.
    fn pictures_drawn(ui: &mut Ui, now: Instant) -> usize {
        ui.update();
        ui.paint(now)
            .primitives
            .iter()
            .filter(|p| matches!(p, Primitive::Image(_)))
            .count()
    }

    /// The first frame has the bar where it sets out from, and the window at rest has it where it
    /// stops. No GPU is needed.
    #[test]
    fn a_window_comes_to_rest_with_what_moves_where_it_stops() {
        let mut ui = laid_out(a_bar_that_grows_once_laid_out);
        let start = Instant::now();
        assert_eq!(red_widths(&mut ui, start), [10]);
        let end = settle(&mut ui, start, |_| false);
        assert!(!ui.animating());
        assert!(end - start > Duration::from_secs(2), "{:?}", end - start);
        assert!(end - start < SETTLING_AT_MOST, "it stopped by itself");
        assert_eq!(red_widths(&mut ui, end), [100]);
    }

    /// What never stops is given [`SETTLING_AT_MOST`] of frames, and then shown where it is: by
    /// then the bar is whole.
    #[test]
    fn what_never_stops_is_given_its_frames_and_shown_where_they_leave_it() {
        let mut ui = laid_out(a_bar_that_grows_for_ever);
        let start = Instant::now();
        let end = settle(&mut ui, start, |_| false);
        assert!(ui.animating());
        assert_eq!(end - start, SETTLING_AT_MOST);
        assert_eq!(red_widths(&mut ui, end), [150]);
    }

    /// With nothing that moves, no frame is run: the picture at rest is the first frame.
    #[test]
    fn what_does_not_move_is_given_no_frame() {
        use anti_webui_core::prelude::*;
        let mut ui = laid_out(|| {
            div()
                .w(200.0)
                .h(40.0)
                .bg(rgb(0x000000))
                .child(div().w(60.0).h(20.0).bg(rgb(0xff0000)))
        });
        let start = Instant::now();
        assert_eq!(settle(&mut ui, start, |_| false), start);
        assert_eq!(red_widths(&mut ui, start), [60]);
    }

    /// A picture that comes into view as the window comes to rest is asked for as it is painted,
    /// in the last frame, and waited for: the window at rest shows it.
    #[test]
    fn a_picture_that_comes_into_view_as_it_moves_is_waited_for() {
        let mut ui = laid_out(a_picture_once_the_bar_has_stopped);
        let start = Instant::now();
        assert_eq!(pictures_drawn(&mut ui, start), 0);
        let end = settle(&mut ui, start, |_| false);
        assert!(!ui.animating());
        assert!(end - start < SETTLING_AT_MOST, "it stopped by itself");
        assert_eq!(red_widths(&mut ui, end), [100]);
        assert_eq!(pictures_drawn(&mut ui, end), 1);
    }

    /// Where across the layers of a frame are put, in physical pixels.
    fn layer_xs(ui: &mut Ui, now: Instant) -> Vec<f64> {
        ui.update();
        ui.paint(now)
            .primitives
            .iter()
            .filter_map(|p| match p {
                Primitive::Layer(l) => Some(l.transform.e),
                _ => None,
            })
            .collect()
    }

    /// A box that stopped between pixels is there in the first frame, and on whole ones at rest,
    /// one frame on.
    #[test]
    fn what_stopped_between_pixels_is_put_on_whole_ones() {
        use anti_webui_core::prelude::*;
        let view = || {
            div().w(200.0).h(40.0).child(
                div()
                    .w(20.0)
                    .h(20.0)
                    .bg(rgb(0xff0000))
                    .dyn_style(|s| s.translate_x(10.5_f32)),
            )
        };
        let start = Instant::now();
        assert_eq!(layer_xs(&mut laid_out(view), start), [10.5]);
        let mut ui = laid_out(view);
        let end = settle(&mut ui, start, |_| false);
        assert_eq!(end - start, Duration::from_millis(16));
        assert_eq!(layer_xs(&mut ui, end), [11.0]);
    }

    /// The same in pictures: [`render_driven_rgba`], a moment, has the bar where it sets out from,
    /// and [`render_rgba`], [`render_settled_rgba`] and [`render_with_popups_rgba`] where it
    /// stops, and what never stops is drawn all the same.
    #[test]
    fn pictures_at_rest_show_what_moves_where_it_stops() {
        let _gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
        let (w, h) = (200, 40);
        let first = match render_driven_rgba(w, h, 1.0, a_bar_that_grows_once_laid_out, |_| {}) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipping: {e}");
                return;
            }
        };
        let reach = |p: &[u8]| {
            (0..w)
                .take_while(|&x| px(p, w, x, 10) == [255, 0, 0, 255])
                .count()
        };
        assert_eq!(reach(&first), 10);
        let at_rest = render_rgba(w, h, 1.0, a_bar_that_grows_once_laid_out);
        assert_eq!(reach(&at_rest.unwrap()), 100);
        let settled = render_settled_rgba(w, h, 1.0, a_bar_that_grows_once_laid_out, |_| {});
        assert_eq!(reach(&settled.unwrap()), 100);
        let popups = render_with_popups_rgba(w, h, 1.0, a_bar_that_grows_once_laid_out, |_| {});
        assert_eq!(reach(&popups.unwrap()), 100);
        let never = render_settled_rgba(w, h, 1.0, a_bar_that_grows_for_ever, |_| {});
        assert_eq!(reach(&never.unwrap()), 150);
    }

    /// A popup with a popup on it, and one on that, and nothing that moves.
    fn a_popup_on_a_popup() -> impl anti_webui_core::view::IntoView {
        use anti_webui_core::prelude::*;
        div().w(200.0).h(160.0).bg(rgb(0x000000)).child(
            div().w(100.0).h(50.0).child(
                popup().placement(Placement::BelowStart).gap(4).child(
                    div().w(100.0).h(20.0).bg(rgb(0xff0000)).child(
                        popup().placement(Placement::RightStart).child(
                            div().w(30.0).h(20.0).bg(rgb(0x00ff00)).child(
                                popup()
                                    .placement(Placement::RightStart)
                                    .child(div().w(10.0).h(20.0).bg(rgb(0x0000ff))),
                            ),
                        ),
                    ),
                ),
            ),
        )
    }

    #[test]
    fn a_popup_asked_for_once_its_parent_is_placed_is_shown_too() {
        // Each inner popup is asked for only once the one it is on has been placed, which is an
        // answer, not something moving: it has to count as a reason for another frame, and what
        // the last update asked for has to be answered before settling stops.
        let mut ui = Ui::new(a_popup_on_a_popup);
        ui.handle_event(WindowEvent::Resized {
            size: SizeI::new(200, 160),
            scale: Scale::from_f64(1.0),
        });
        ui.handle_event(WindowEvent::Focused(true));
        ui.update();
        ui.update();
        let mut configured = Vec::new();
        let start = Instant::now();
        let now = settle(&mut ui, start, |ui| {
            let mut answered = false;
            for request in ui.take_requests() {
                if let PlatformRequest::ShowPopup(p) | PlatformRequest::UpdatePopup(p) = request {
                    configured.push(p.id);
                    let origin = place(&p, Scale::from_f64(1.0));
                    let (id, size) = (p.id, p.wanted);
                    ui.handle_event(WindowEvent::PopupConfigured { id, origin, size });
                    answered = true;
                }
            }
            answered
        });
        ui.update();
        let frame = ui.paint_frame(now);
        configured.sort_by_key(|id| id.0);
        configured.dedup();
        assert_eq!(configured.len(), 3, "all three popups were placed");
        assert_eq!(frame.popups.len(), 3, "all three popups are painted");
        assert!(
            now - start < Duration::from_secs(1),
            "{:?} of frames",
            now - start
        );
    }
}
