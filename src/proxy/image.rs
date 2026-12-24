//! `GET /api/proxy/image`: any upstream picture (WebP, AVIF, PNG, ...) becomes a small JPEG that iOS 10 can show.
//!
//! Addresses are signed by the server, so only pictures Rustflix itself listed can be fetched.

use crate::{
    error::{AppError, Result},
    media::ffmpeg,
    net::{self, read_limited},
    state::App,
};
use axum::{
    body::Body,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::Response,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use image::{DynamicImage, ImageReader, Limits, codecs::jpeg::JpegEncoder, imageops::FilterType};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{io::Cursor, path::Path};
use tokio::sync::Semaphore;

const MAX_BYTES: usize = 20 * 1024 * 1024;
const JPEG_QUALITY: u8 = 78;
/// Requested widths snap to these, so the cache cannot be flooded with near-duplicates.
const WIDTHS: [u32; 6] = [LIGHT_WIDTH, 160, 360, 480, 640, 1280];
/// The smallest size is not a picture but a light: blurred and a little more colourful, it is stretched behind
/// whole pages. Blurring it here costs nothing, while a blur filter would overload the iPad 4.
pub const LIGHT_WIDTH: u32 = 64;
const LIGHT_QUALITY: u8 = 92;
pub const POSTER_WIDTH: u32 = 360;
pub const BACKDROP_WIDTH: u32 = 1280;
/// Card colour behind transparent logos (`#14141c`).
const BACKGROUND: [u8; 3] = [0x14, 0x14, 0x1c];

static DECODERS: Semaphore = Semaphore::const_new(4);

pub fn snap_width(w: u32) -> u32 {
    WIDTHS.into_iter().find(|x| *x >= w).unwrap_or(BACKDROP_WIDTH)
}

pub fn hex_digest(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize().iter().take(20).map(|b| format!("{b:02x}")).collect()
}

/// Signs picture addresses with a key kept in the database, so links stay valid across restarts.
pub struct Signer {
    key: [u8; 32],
}

impl Signer {
    pub fn new(key: [u8; 32]) -> Self {
        Self { key }
    }

    fn mac(&self, url: &str, connection: &str) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key).expect("HMAC accepts any key length");
        mac.update(url.as_bytes());
        mac.update(b"\n");
        mac.update(connection.as_bytes());
        mac
    }

    pub fn image_path(&self, url: &str, connection: &str, width: u32) -> String {
        let sig = URL_SAFE_NO_PAD.encode(&self.mac(url, connection).finalize().into_bytes()[..]);
        format!(
            "/api/proxy/image?url={}&c={connection}&s={sig}&w={width}",
            utf8_percent_encode(url, NON_ALPHANUMERIC)
        )
    }

    fn verify(&self, url: &str, connection: &str, sig: &str) -> bool {
        URL_SAFE_NO_PAD.decode(sig).is_ok_and(|s| self.mac(url, connection).verify_slice(&s).is_ok())
    }
}

#[derive(Deserialize)]
pub struct ImageQuery {
    url: String,
    #[serde(default)]
    c: String,
    #[serde(default)]
    s: String,
    #[serde(default = "default_width")]
    w: u32,
}

fn default_width() -> u32 {
    POSTER_WIDTH
}

/// Decodes, flattens transparency, shrinks to `width` (never enlarges) and encodes as baseline JPEG.
pub fn to_jpeg(bytes: &[u8], width: u32) -> Result<Vec<u8>> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| AppError::Unsupported(format!("Unreadable picture: {e}")))?;
    encode_jpeg(&img, width)
}

fn encode_jpeg(img: &DynamicImage, width: u32) -> Result<Vec<u8>> {
    let scaled;
    let img = if img.width() > width {
        let height = (u64::from(img.height()) * u64::from(width) / u64::from(img.width())).max(1) as u32;
        scaled = img.resize_exact(width, height, FilterType::CatmullRom);
        &scaled
    } else {
        img
    };
    let rgb = if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let p = rgba.get_pixel(x, y).0;
            let a = u32::from(p[3]);
            let mix = |i: usize| ((u32::from(p[i]) * a + u32::from(BACKGROUND[i]) * (255 - a)) / 255) as u8;
            image::Rgb([mix(0), mix(1), mix(2)])
        })
    } else {
        img.to_rgb8()
    };
    let (rgb, quality) = if width == LIGHT_WIDTH { (light(&rgb), LIGHT_QUALITY) } else { (rgb, JPEG_QUALITY) };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&rgb)
        .map_err(|e| AppError::Internal(format!("JPEG encoding: {e}")))?;
    Ok(out)
}

/// Blurs away every detail and strengthens the colours, which averaging has dulled.
fn light(img: &image::RgbImage) -> image::RgbImage {
    let mut out = image::imageops::blur(img, 3.0);
    for p in out.pixels_mut() {
        let [r, g, b] = p.0.map(f32::from);
        let grey = 0.299 * r + 0.587 * g + 0.114 * b;
        p.0 = [r, g, b].map(|c| (grey + (c - grey) * 1.35).clamp(0.0, 255.0) as u8);
    }
    out
}

/// Converts on a worker thread; formats the `image` crate cannot read (AVIF, HEIC) go through FFmpeg.
pub async fn convert(app: &App, bytes: Vec<u8>, width: u32) -> Result<Vec<u8>> {
    let _permit = DECODERS.acquire().await.map_err(|_| AppError::Internal("Shutting down".into()))?;
    let bytes = std::sync::Arc::new(bytes);
    let input = bytes.clone();
    let first = tokio::task::spawn_blocking(move || to_jpeg(&input, width))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    match first {
        Err(AppError::Unsupported(reason)) => {
            let png = ffmpeg::image_to_png(app, &bytes).await.map_err(|_| AppError::Unsupported(reason))?;
            tokio::task::spawn_blocking(move || to_jpeg(&png, width))
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?
        }
        other => other,
    }
}

pub fn jpeg_response(bytes: Vec<u8>, etag: &str) -> Result<Response> {
    Response::builder()
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(header::CONTENT_LENGTH, bytes.len())
        .header(header::CACHE_CONTROL, "public, max-age=2592000")
        .header(header::ETAG, format!("\"{etag}\""))
        .body(Body::from(bytes))
        .map_err(|e| AppError::Internal(e.to_string()))
}

pub fn not_modified(headers: &HeaderMap, etag: &str) -> Option<Response> {
    let sent = headers.get(header::IF_NONE_MATCH)?.to_str().ok()?;
    (sent.trim_start_matches("W/").trim_matches('"') == etag).then(|| {
        let mut r = Response::new(Body::empty());
        *r.status_mut() = StatusCode::NOT_MODIFIED;
        r
    })
}

/// Writes through a temporary name, so a half-written file is never served.
pub async fn write_cache(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let tmp = path.with_extension(format!("{:08x}.tmp", rand::random::<u32>()));
    tokio::fs::write(&tmp, bytes).await?;
    if tokio::fs::rename(&tmp, path).await.is_err() {
        // Another request finished the same picture first.
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    Ok(())
}

pub async fn handler(State(app): State<App>, headers: HeaderMap, Query(q): Query<ImageQuery>) -> Result<Response> {
    if !app.signer.verify(&q.url, &q.c, &q.s) {
        return Err(AppError::Forbidden("This picture address was not issued by Rustflix".into()));
    }
    let width = snap_width(q.w);
    let name = hex_digest(&[&q.url, &q.c, &width.to_string()]);
    if let Some(r) = not_modified(&headers, &name) {
        return Ok(r);
    }
    let path = app.cfg.images_dir().join(&name[..2]).join(format!("{name}.jpg"));
    if let Ok(bytes) = tokio::fs::read(&path).await {
        return jpeg_response(bytes, &name);
    }
    let access = app.access_for(&q.c);
    let url = net::parse_url(&q.url, access.allow_private)?;
    let mut req = app
        .http
        .client(&q.c, access.allow_private)?
        .get(url.clone())
        .header(header::ACCEPT, "image/avif,image/webp,image/png,image/jpeg,*/*;q=0.8");
    for (k, v) in access.headers_for(&url) {
        req = req.header(k, v);
    }
    let resp = req.send().await?;
    if !resp.status().is_success() {
        return Err(AppError::Upstream(format!("Picture not available ({})", resp.status().as_u16())));
    }
    let bytes = read_limited(resp, MAX_BYTES).await?;
    let jpeg = convert(&app, bytes, width).await?;
    write_cache(&path, &jpeg).await?;
    jpeg_response(jpeg, &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    fn sample(format: ImageFormat, w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
        let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(w, h, Rgba(px)));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn webp_becomes_a_resized_jpeg() {
        let webp = sample(ImageFormat::WebP, 1000, 1500, [200, 30, 30, 255]);
        assert_eq!(&webp[8..12], b"WEBP");
        let jpg = to_jpeg(&webp, 360).unwrap();
        assert_eq!(image::guess_format(&jpg).unwrap(), ImageFormat::Jpeg);
        let back = image::load_from_memory(&jpg).unwrap();
        assert_eq!((back.width(), back.height()), (360, 540));
        let p = back.to_rgb8().get_pixel(100, 100).0;
        assert!(p[0] > 185 && p[1] < 50, "{p:?}");
    }

    #[test]
    fn transparency_uses_the_card_colour_and_small_pictures_stay_small() {
        let png = sample(ImageFormat::Png, 80, 40, [255, 255, 255, 0]);
        let back = image::load_from_memory(&to_jpeg(&png, 360).unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (80, 40));
        let p = back.to_rgb8().get_pixel(10, 10).0;
        assert!(p.iter().zip(BACKGROUND).all(|(a, b)| a.abs_diff(b) < 4), "{p:?}");
    }

    #[test]
    fn signatures_cover_address_and_connection() {
        let s = Signer::new([7; 32]);
        let path = s.image_path("https://a.test/x y.webp?a=1&b=2", "conn-1", 360);
        let q = path.split_once('?').unwrap().1;
        let sig = q.split('&').find_map(|p| p.strip_prefix("s=")).unwrap();
        assert!(s.verify("https://a.test/x y.webp?a=1&b=2", "conn-1", sig));
        assert!(!s.verify("https://a.test/other.webp", "conn-1", sig));
        assert!(!s.verify("https://a.test/x y.webp?a=1&b=2", "conn-2", sig));
        assert!(!Signer::new([8; 32]).verify("https://a.test/x y.webp?a=1&b=2", "conn-1", sig));
        assert!(!s.verify("https://a.test/x y.webp?a=1&b=2", "conn-1", ""));
    }

    #[test]
    fn widths_snap() {
        assert_eq!([1, 100, 300, 361, 9999].map(snap_width), [64, 160, 360, 480, 1280]);
    }

    #[test]
    fn the_light_size_is_a_soft_wash() {
        let half = RgbaImage::from_fn(640, 960, |x, _| if x < 320 { Rgba([0, 0, 0, 255]) } else { Rgba([255, 255, 255, 255]) });
        let mut png = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(half).write_to(&mut png, ImageFormat::Png).unwrap();
        let row = |width: u32| -> Vec<u8> {
            let img = image::load_from_memory(&to_jpeg(png.get_ref(), width).unwrap()).unwrap().to_rgb8();
            assert_eq!(img.width(), width);
            (0..width).map(|x| img.get_pixel(x, 48).0[0]).collect()
        };
        let steepest = |row: Vec<u8>| row.windows(2).map(|p| p[0].abs_diff(p[1])).max().unwrap();
        assert!(steepest(row(LIGHT_WIDTH)) < 60, "the edge must be gone");
        assert!(steepest(row(160)) > 150, "ordinary sizes stay sharp");
    }

    #[test]
    fn garbage_is_unsupported_not_a_crash() {
        assert!(matches!(to_jpeg(b"<svg></svg>", 360), Err(AppError::Unsupported(_))));
    }
}
