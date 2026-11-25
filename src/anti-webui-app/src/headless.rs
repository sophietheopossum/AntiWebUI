//! Offscreen rendering for snapshot tests and screenshots.

use anti_webui_core::Ui;
use anti_webui_core::event::WindowEvent;
use anti_webui_core::geometry::{Scale, SizeI};
use anti_webui_core::view::IntoView;
use anti_webui_wgpu::{Gpu, Renderer};
use std::path::Path;
use std::time::Instant;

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
}
