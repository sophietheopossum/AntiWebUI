//! Offscreen rendering for snapshot tests and screenshots.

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

/// Renders `view` at the given physical size and scale and returns RGBA8 pixels.
pub fn render_rgba<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    render_driven_rgba(width, height, scale, view, |_| {})
}

/// Like [`render_rgba`], but lets `drive` feed events to the UI before the frame is painted.
pub fn render_driven_rgba<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
    drive: impl FnOnce(&mut Ui),
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let gpu = Gpu::headless()?;
    let mut renderer = Renderer::new(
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
    let mut now = Instant::now();
    if ui.wait_for_images(std::time::Duration::from_secs(30)) {
        // What pictures bring along when they arrive, like fading in, is part of how they look.
        for _ in 0..60 {
            now += std::time::Duration::from_millis(16);
            ui.animate(now);
            ui.update();
            ui.paint(now);
        }
    }
    ui.update();
    let scene = ui.paint(now);
    Ok(gpu.render_to_rgba(&mut renderer, &scene))
}

/// Like [`render_driven_rgba`], with the popups that are open once `drive` is done, a menu say,
/// drawn over the window: each where its placement puts it beside its anchor and at the size it
/// asks for, as a platform with room for it would, after a second of frames to open in. Nothing
/// moves a popup that does not fit, so the picture needs room for it. A popup shows only if
/// `drive` leaves its request to show it, that is, does not call [`Ui::take_requests`] after it
/// opened.
pub fn render_with_popups_rgba<V: IntoView>(
    width: u32,
    height: u32,
    scale: f64,
    view: impl FnOnce() -> V,
    drive: impl FnOnce(&mut Ui),
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let gpu = Gpu::headless()?;
    let mut renderer = Renderer::new(
        &gpu.device,
        anti_webui_wgpu::wgpu::TextureFormat::Rgba8Unorm,
    );
    let scale = Scale::from_f64(scale);
    let mut ui = Ui::new(view);
    ui.handle_event(WindowEvent::Resized {
        size: SizeI::new(width as i32, height as i32),
        scale,
    });
    ui.handle_event(WindowEvent::Focused(true));
    ui.update();
    drive(&mut ui);
    ui.wait_for_images(Duration::from_secs(30));
    let mut placed = Vec::new();
    let mut now = Instant::now();
    for _ in 0..60 {
        ui.update();
        for request in ui.take_requests() {
            if let PlatformRequest::ShowPopup(p) | PlatformRequest::UpdatePopup(p) = request {
                let origin = place(&p, scale);
                placed.retain(|(id, _)| *id != p.id);
                placed.push((p.id, origin));
                let (id, size) = (p.id, p.wanted);
                ui.handle_event(WindowEvent::PopupConfigured { id, origin, size });
            }
        }
        now += Duration::from_millis(16);
        ui.animate(now);
        ui.update();
        ui.paint_frame(now);
    }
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

/// Renders `view` into a PNG file.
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

    /// The last chunk of every PNG file: IEND, with no data and its CRC.
    const IEND: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];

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
}
