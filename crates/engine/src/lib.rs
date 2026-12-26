//! Thin wrapper around the pinned Blitz engine. Swappable behind this API.

use anyrender::{AntiAliasing, PaintScene as _, render_to_buffer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{DocumentConfig, util::Color};
use blitz_html::HtmlDocument;
use blitz_net::Provider;
use blitz_paint::paint_scene;
use blitz_traits::shell::{ColorScheme, Viewport};
use peniko::Fill;
use peniko::kurbo::Rect;
use std::fmt;
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;
use url::Url;

const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:128.0) Gecko/20100101 Firefox/128.0";
const MAX_ASSET_ROUNDS: usize = 10_000;

#[derive(Debug)]
pub enum Error {
    InvalidUrl(String),
    Fetch(String),
    Png(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidUrl(s) => write!(f, "invalid url: {s}"),
            Error::Fetch(s) => write!(f, "fetch failed: {s}"),
            Error::Png(s) => write!(f, "png encode failed: {s}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub max_height: u32,
    pub scroll_y: f64,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            width: 1200,
            height: 800,
            scale: 1.0,
            max_height: 4000,
            scroll_y: 0.0,
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Timings {
    pub fetch_ms: f64,
    pub parse_ms: f64,
    pub assets_ms: f64,
    pub layout_ms: f64,
    pub paint_ms: f64,
    pub total_ms: f64,
    pub asset_rounds: u32,
    pub content_height: f64,
}

#[derive(Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA8 pixels.
    pub buffer: Vec<u8>,
    pub timings: Timings,
}

/// Parse a bare host or URL; bare hosts get `https://`.
pub fn parse_url(input: &str) -> Result<Url, Error> {
    let candidate = if input.contains("://") || input.starts_with("file:") {
        input.to_owned()
    } else {
        format!("https://{input}")
    };
    Url::parse(&candidate).map_err(|e| Error::InvalidUrl(format!("{input}: {e}")))
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// Returns HTML plus the final URL after redirects.
pub async fn fetch_html(url: &Url) -> Result<(String, Url), Error> {
    match url.scheme() {
        "file" => {
            let path = url
                .to_file_path()
                .map_err(|_| Error::Fetch(format!("bad file url: {url}")))?;
            let bytes = std::fs::read(&path)
                .map_err(|e| Error::Fetch(format!("{}: {e}", path.display())))?;
            Ok((String::from_utf8_lossy(&bytes).into_owned(), url.clone()))
        }
        "http" | "https" => {
            let response = reqwest::Client::new()
                .get(url.clone())
                .header("User-Agent", USER_AGENT)
                .send()
                .await
                .map_err(|e| Error::Fetch(e.to_string()))?
                .error_for_status()
                .map_err(|e| Error::Fetch(e.to_string()))?;
            let final_url = response.url().clone();
            let html = response
                .text()
                .await
                .map_err(|e| Error::Fetch(e.to_string()))?;
            Ok((html, final_url))
        }
        other => Err(Error::Fetch(format!("unsupported scheme: {other}"))),
    }
}

pub async fn render(url: &Url, opts: &RenderOptions) -> Result<Frame, Error> {
    let total_start = Instant::now();
    let mut timings = Timings::default();

    let t = Instant::now();
    let (html, final_url) = fetch_html(url).await?;
    timings.fetch_ms = ms(t);

    let width = opts.width.max(1);
    let height = opts.height.max(1);
    let scale = if opts.scale > 0.0 { opts.scale } else { 1.0 };
    let scale_u32 = (scale.ceil() as u32).max(1);
    let net = Arc::new(Provider::new(None));

    let t = Instant::now();
    let mut document = HtmlDocument::from_markup(
        &html,
        DocumentConfig {
            base_url: Some(final_url.to_string()),
            net_provider: Some(Arc::clone(&net) as _),
            viewport: Some(Viewport::new(
                width * scale_u32,
                height * scale_u32,
                scale,
                ColorScheme::Light,
            )),
            ..Default::default()
        },
    );
    timings.parse_ms = ms(t);

    let t = Instant::now();
    let mut rounds: u32 = 0;
    loop {
        document.resolve_at_time_origin();
        if net.is_empty() || rounds as usize >= MAX_ASSET_ROUNDS {
            break;
        }
        rounds += 1;
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    timings.assets_ms = ms(t);
    timings.asset_rounds = rounds;

    let t = Instant::now();
    document.as_mut().resolve_at_time_origin();
    timings.layout_ms = ms(t);

    let t = Instant::now();
    let computed_height = document.as_ref().root_element().final_layout().size.height;
    timings.content_height = computed_height as f64;
    let render_width = (width as f32 * scale).round() as u32;
    let render_height = ((computed_height as f64)
        .max(height as f64)
        .min(opts.max_height.max(1) as f64)
        * scale as f64)
        .round() as u32;

    let buffer = render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| {
            scene.fill(
                Fill::NonZero,
                Default::default(),
                Color::WHITE,
                Default::default(),
                &Rect::new(0.0, 0.0, render_width as f64, render_height as f64),
                AntiAliasing::Enabled,
            );
            paint_scene(
                scene,
                document.as_mut(),
                1.0,
                render_width,
                render_height,
                0,
                opts.scroll_y.max(0.0) as u32,
            );
        },
        render_width,
        render_height,
    );
    timings.paint_ms = ms(t);
    timings.total_ms = ms(total_start);

    Ok(Frame {
        width: render_width,
        height: render_height,
        buffer,
        timings,
    })
}

pub fn encode_png(buffer: &[u8], width: u32, height: u32) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| Error::Png(e.to_string()))?;
    writer
        .write_image_data(buffer)
        .map_err(|e| Error::Png(e.to_string()))?;
    writer.finish().map_err(|e| Error::Png(e.to_string()))?;
    Ok(out)
}

pub fn write_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), Error> {
    let mut file =
        std::fs::File::create(path).map_err(|e| Error::Png(format!("{}: {e}", path.display())))?;
    file.write_all(bytes)
        .map_err(|e| Error::Png(format!("{}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::{RenderOptions, encode_png, parse_url};

    #[test]
    fn bare_host_gets_https() {
        let url = parse_url("example.com").unwrap();
        assert_eq!(url.as_str(), "https://example.com/");
    }

    #[test]
    fn explicit_and_file_urls_kept() {
        let http = parse_url("http://example.com").unwrap();
        assert_eq!(http.as_str(), "http://example.com/");
        let file = parse_url("file:///C:/tmp/page.html").unwrap();
        assert_eq!(file.scheme(), "file");
    }

    #[test]
    fn png_encoder_writes_signature_and_size() {
        let bytes = encode_png(&vec![255u8; 16], 2, 2).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&bytes[16..24], &[0, 0, 0, 2, 0, 0, 0, 2]);
        let _ = RenderOptions::default();
    }

    #[test]
    fn default_scroll_y_is_zero() {
        let opts = RenderOptions::default();
        assert_eq!(opts.scroll_y, 0.0);
    }
}
