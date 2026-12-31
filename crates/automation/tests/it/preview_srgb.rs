//! A headless preview (`doc.render`, MCP `render_preview`) is a PNG without a colour profile, which its readers take
//! as sRGB. It holds the document's colours converted to sRGB, as the canvas shows them on an sRGB display, not the
//! document's own numbers.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use photocraft_automation::Headless;
use photocraft_doc::{Document, Rect};
use photocraft_engine::color_cmds::ColorExt;
use photocraft_io::{BandRenderer, CpuRenderer, IoError, RenderBand, RenderError};
use serde_json::json;

/// The pixels of the active document's preview. Every document here is one flat colour.
fn preview_pixels(h: &mut Headless, max_side: u32) -> Vec<u8> {
    let png = h.render_png(None, max_side).expect("a preview");
    photocraft_codecs::decode(&png).expect("a PNG").to_rgba8()
}

/// The colour of the active document's preview.
fn preview(h: &mut Headless, max_side: u32) -> [u8; 4] {
    preview_pixels(h, max_side).as_chunks::<4>().0[0]
}

/// The colour of the active document in its own numbers: the composite as it is stored.
fn stored(h: &Headless) -> [u8; 4] {
    photocraft_compose::thumbnail(&h.session.active().expect("a document").doc, 16).pixels.as_chunks::<4>().0[0]
}

/// Within one 8-bit level in every channel.
fn close(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1)
}

/// Edit › Convert to Profile changes a document's numbers and keeps its colours, so the preview stays where it was:
/// to a wide gamut, to linear light, and from the default working gray (Dot Gain 20 %) to the sRGB tone curve.
#[test]
fn a_conversion_that_keeps_the_colours_keeps_the_preview() {
    for (new, profile) in [
        (json!({"depth": 16, "profile": "srgb"}), "prophoto-compat"),
        (json!({"depth": 32, "profile": "srgb"}), "linear-srgb"),
        (json!({"mode": "grayscale", "depth": 16}), "sgray"),
    ] {
        let mut h = Headless::new();
        let mut params = new.clone();
        params["width"] = json!(48);
        params["height"] = json!(32);
        params["background"] = json!("#c82b2a");
        h.command_run("file.new", params).unwrap();
        let before = (stored(&h), preview(&mut h, 16), preview(&mut h, 0));
        h.command_run("edit.convertToProfile", json!({"profile": profile})).unwrap();
        let after = (stored(&h), preview(&mut h, 16), preview(&mut h, 0));
        assert!(!close(before.0, after.0), "{new} to {profile}: the conversion changes the numbers, {:?} to {:?}", before.0, after.0);
        assert!(close(before.1, after.1), "{new} to {profile}: the scaled preview moved from {:?} to {:?}", before.1, after.1);
        assert!(close(before.2, after.2), "{new} to {profile}: the full-size preview moved from {:?} to {:?}", before.2, after.2);
    }
}

/// An untagged document is previewed in Color Settings' working space, as the canvas shows it. An automation session
/// may not read a working space that is a profile file: it previews the document in the built-in one.
#[test]
fn an_untagged_document_previews_in_the_working_space_the_session_may_read() {
    let outside = tempfile::Builder::new().prefix("photocraft-preview-working-").tempdir().unwrap();
    let file = outside.path().join("rgb.icc");
    std::fs::write(&file, craft_cms::Builtin::ProPhotoCompat.profile().to_bytes().as_slice()).unwrap();
    let file = file.to_string_lossy().into_owned();
    let untagged = |mut h: Headless, working_rgb: &str| {
        h.command_run("file.new", json!({"width": 16, "height": 16, "background": "#c82b2a", "profile": "srgb"})).unwrap();
        h.command_run("edit.assignProfile", json!({"profile": "none"})).unwrap();
        h.session.color_mut().settings.working_rgb = working_rgb.into();
        (stored(&h), preview(&mut h, 0))
    };

    let (numbers, in_srgb) = untagged(Headless::trusted_local(), "srgb");
    assert_eq!(in_srgb, numbers, "sRGB numbers are their own preview");
    let (_, in_prophoto) = untagged(Headless::trusted_local(), "prophoto-compat");
    assert!(!close(in_prophoto, numbers), "the same numbers are another colour in ProPhoto RGB: {in_prophoto:?}");
    let (_, local) = untagged(Headless::trusted_local(), &file);
    assert!(close(local, in_prophoto), "a local session reads the working space file: {local:?}, not {in_prophoto:?}");
    let (_, automation) = untagged(Headless::new(), &file);
    assert_eq!(automation, numbers, "an automation session takes the built-in working space instead of the file");
}

/// Renders on the CPU and counts its calls.
struct CountingRenderer(Arc<AtomicUsize>);

impl BandRenderer for CountingRenderer {
    fn render_bands(
        &mut self,
        doc: &Document,
        rect: Rect,
        band_rows: i32,
        ctl: &photocraft_raster::Interrupt<'_>,
        sink: &mut dyn FnMut(RenderBand) -> Result<(), IoError>,
    ) -> Result<(), RenderError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        let mut cpu = CpuRenderer;
        cpu.render_bands(doc, rect, band_rows, ctl, sink)
    }
}

/// A custom renderer returns the document's own numbers, so it renders a full-size preview only where those are sRGB
/// already. The preview of a document in another profile is composed and converted on the CPU, which a warning
/// says, and is the preview a session without a renderer returns.
#[test]
fn a_renderer_renders_only_the_full_size_previews_that_need_no_conversion() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut h = Headless::trusted_local();
    h.command_run("file.new", json!({"width": 48, "height": 32, "depth": 16, "background": "#c82b2a", "profile": "srgb"})).unwrap();
    h.set_renderer(Some(Box::new(CountingRenderer(calls.clone()))));

    assert_eq!(preview(&mut h, 0), stored(&h), "an sRGB document's preview is its own numbers");
    assert!(calls.load(Ordering::Relaxed) > 0, "the renderer rendered the sRGB document's full-size preview");
    let diagnostics = h.drain_diagnostics();
    assert!(!diagnostics.iter().any(|d| d.contains("converted to sRGB")), "{diagnostics:?}");

    h.command_run("edit.convertToProfile", json!({"profile": "prophoto-compat"})).unwrap();
    let rendered = calls.load(Ordering::Relaxed);
    let with_renderer = preview_pixels(&mut h, 0);
    assert_eq!(calls.load(Ordering::Relaxed), rendered, "the renderer was not asked for values that need a conversion");
    let diagnostics = h.drain_diagnostics();
    assert!(diagnostics.iter().any(|d| d.contains("converted to sRGB")), "the CPU fallback is reported: {diagnostics:?}");
    h.set_renderer(None);
    assert_eq!(preview_pixels(&mut h, 0), with_renderer, "the same preview with and without a renderer");
    assert!(h.drain_diagnostics().is_empty(), "no renderer, no fallback to report");
}
