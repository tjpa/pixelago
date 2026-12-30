//! Pictures the app shows, uploads and saves: PNG, WebP, TIFF and QOI (what Save image writes), and JPEG, GIF, BMP,
//! TGA and PNM (what Load image also reads; a JPEG an earlier Pixelago saved still carries its graph). A picture is turned upright by its orientation (a JPEG's or WebP's EXIF, a
//! TIFF's tag), as the engine's Load image reads it; an animated GIF or WebP gives its first frame.

use image::{ImageDecoder, ImageFormat};

/// The extensions of the picture files the engine reads (for file dialogs).
pub const EXTENSIONS: [&str; 15] = [
    "png", "jpg", "jpeg", "webp", "tif", "tiff", "qoi", "gif", "bmp", "tga", "pnm", "ppm", "pgm", "pbm", "pam",
];

/// The kinds, as a user reads them.
pub const KINDS: &str = "PNG, JPEG, WebP, TIFF, QOI, GIF, BMP, TGA or PNM";

/// A picture's kind, from its first bytes (a TGA, which has no signature, when its header reads as one).
pub fn kind(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(ImageFormat::Jpeg)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some(ImageFormat::WebP)
    } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
        Some(ImageFormat::Tiff)
    } else if bytes.starts_with(b"qoif") {
        Some(ImageFormat::Qoi)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(ImageFormat::Gif)
    } else if bytes.starts_with(b"BM") {
        Some(ImageFormat::Bmp)
    } else if bytes.len() >= 3
        && bytes[0] == b'P'
        && (b'1'..=b'7').contains(&bytes[1])
        && bytes[2].is_ascii_whitespace()
    {
        Some(ImageFormat::Pnm)
    } else if image::codecs::tga::TgaDecoder::new(std::io::Cursor::new(bytes)).is_ok() {
        Some(ImageFormat::Tga)
    } else {
        None
    }
}

/// A picture decoded, upright.
pub fn decode(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut dec = image::ImageReader::with_format(std::io::Cursor::new(bytes), kind(bytes)?)
        .into_decoder()
        .ok()?;
    let turn = dec.orientation().ok()?;
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(turn);
    Some(img)
}

/// The graph a picture Pixelago saved carries: a PNG's iTXt chunk "pixelago", a JPEG's comment segments
/// "pixelago:" (the graph's parts, in order), or a WebP's or TIFF's XMP element `pixelago:graph`. (A QOI has none.)
pub fn graph(bytes: &[u8]) -> Option<serde_json::Value> {
    match kind(bytes)? {
        ImageFormat::Png => png_graph(bytes),
        ImageFormat::Jpeg => jpeg_graph(bytes),
        ImageFormat::WebP => {
            let mut dec = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
            xmp_graph(dec.xmp_metadata().ok()??)
        }
        ImageFormat::Tiff => {
            let mut dec = image::codecs::tiff::TiffDecoder::new(std::io::Cursor::new(bytes)).ok()?;
            xmp_graph(dec.xmp_metadata().ok()??)
        }
        _ => None,
    }
}

fn xmp_graph(x: Vec<u8>) -> Option<serde_json::Value> {
    let x = String::from_utf8(x).ok()?;
    let a = x.find("<pixelago:graph>")? + "<pixelago:graph>".len();
    let b = a + x[a..].find("</pixelago:graph>")?;
    let text = x[a..b].replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    serde_json::from_str(&text).ok()
}

fn png_graph(bytes: &[u8]) -> Option<serde_json::Value> {
    let mut i = 8;
    while i + 12 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[i..i + 4].try_into().ok()?) as usize;
        let kind = &bytes[i + 4..i + 8];
        let data = bytes.get(i + 8..i + 8 + len)?;
        if kind == b"IEND" {
            break;
        }
        if kind == b"iTXt" && data.starts_with(b"pixelago\0") {
            // compression flag (only 0), method, then language tag and translated keyword, each NUL-ended
            let rest = &data[9..];
            if rest.first() != Some(&0) {
                return None;
            }
            let mut r = rest.get(2..)?;
            for _ in 0..2 {
                let z = r.iter().position(|b| *b == 0)?;
                r = &r[z + 1..];
            }
            return serde_json::from_slice(r).ok();
        }
        i += 12 + len;
    }
    None
}

fn jpeg_graph(bytes: &[u8]) -> Option<serde_json::Value> {
    let mut text = Vec::new();
    let mut at = 2;
    // the segments before the scan (each a marker and a length)
    while at + 4 <= bytes.len() && bytes[at] == 0xff {
        let marker = bytes[at + 1];
        if marker == 0xda || marker == 0xd9 {
            break;
        }
        let len = u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]) as usize;
        let data = bytes.get(at + 4..at + 2 + len)?;
        if marker == 0xfe
            && let Some(part) = data.strip_prefix(b"pixelago:")
        {
            text.extend(part);
        }
        at += 2 + len;
    }
    serde_json::from_slice(&text).ok()
}

/// The workflow inside a FLAC or WAV Pixelago saved.
pub fn sound_graph(bytes: &[u8]) -> Option<serde_json::Value> {
    let text = pixelago_protocol::sound_text::read(&mut std::io::Cursor::new(bytes))?;
    serde_json::from_str(&text).ok()
}

/// The workflow inside an MP4 Pixelago saved: the text its index's metadata has under `pixelago`'s key.
pub fn video_graph(bytes: &[u8]) -> Option<serde_json::Value> {
    /// The boxes in `b`: each one's name and contents (a size of 1: the size is 64 bits, after the name).
    fn boxes(mut b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
        std::iter::from_fn(move || {
            let (head, size) = match u32::from_be_bytes(b.get(..4)?.try_into().ok()?) {
                1 => (16, u64::from_be_bytes(b.get(8..16)?.try_into().ok()?).try_into().ok()?),
                n => (8, n as usize),
            };
            let found = (b.get(4..8)?, b.get(head..size)?);
            b = &b[size..];
            Some(found)
        })
    }
    let child = |b, name: &[u8]| boxes(b).find(|(n, _)| *n == name).map(|(_, b)| b);
    let meta = child(child(bytes, b"moov")?, b"meta")?.get(4..)?;
    let key = boxes(child(meta, b"keys")?.get(8..)?).position(|(_, k)| k == b"pixelago")? as u32 + 1;
    let data = child(child(child(meta, b"ilst")?, &key.to_be_bytes())?, b"data")?;
    serde_json::from_slice(data.get(8..)?).ok()
}

/// A picture file's extension, from its bytes.
pub fn ext(bytes: &[u8]) -> &'static str {
    match kind(bytes) {
        Some(ImageFormat::Jpeg) => "jpg",
        Some(ImageFormat::WebP) => "webp",
        Some(ImageFormat::Tiff) => "tif",
        Some(ImageFormat::Qoi) => "qoi",
        Some(ImageFormat::Gif) => "gif",
        Some(ImageFormat::Bmp) => "bmp",
        Some(ImageFormat::Pnm) => "pnm",
        Some(ImageFormat::Tga) => "tga",
        _ => "png",
    }
}

/// What a file dialog calls a picture of these bytes' kind (the native save dialog's).
#[cfg(not(target_arch = "wasm32"))]
pub fn kind_name(bytes: &[u8]) -> &'static str {
    match kind(bytes) {
        Some(ImageFormat::Jpeg) => "JPEG image",
        Some(ImageFormat::WebP) => "WebP image",
        Some(ImageFormat::Tiff) => "TIFF image",
        Some(ImageFormat::Qoi) => "QOI image",
        Some(ImageFormat::Gif) => "GIF image",
        Some(ImageFormat::Bmp) => "BMP image",
        Some(ImageFormat::Pnm) => "PNM image",
        Some(ImageFormat::Tga) => "TGA image",
        _ => "PNG image",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A JPEG with comment segments, as the engine writes one (the graph split in two).
    fn jpeg_with(graph: &str) -> Vec<u8> {
        let img = image::RgbImage::from_fn(40, 20, |x, y| image::Rgb([x as u8 * 6, y as u8 * 12, 90]));
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Jpeg)
            .unwrap();
        let mut com = Vec::new();
        let (a, b) = graph.split_at(graph.len() / 2);
        for part in [a, b] {
            com.extend([0xff, 0xfe]);
            com.extend(((2 + 9 + part.len()) as u16).to_be_bytes());
            com.extend(b"pixelago:");
            com.extend(part.as_bytes());
        }
        out.splice(2..2, com);
        out
    }

    /// The golden pictures (tests/golden): each format Save image writes a graph into, as the engine wrote them. A
    /// picture people have saved must always open with its graph.
    /// A video's workflow is found past boxes of either size, and junk has none.
    #[test]
    fn a_video_gives_its_graph() {
        let boxed = |name: &[u8], inside: &[u8]| [&(inside.len() as u32 + 8).to_be_bytes(), name, inside].concat();
        let keys = [
            &[0, 0, 0, 0, 0, 0, 0, 2][..],
            &boxed(b"mdta", b"other"),
            &boxed(b"mdta", b"pixelago"),
        ]
        .concat();
        let item = |k: u32, v: &[u8]| boxed(&k.to_be_bytes(), &boxed(b"data", &[&[0; 8], v].concat()));
        let ilst = [item(1, b"no"), item(2, b"{\"nodes\": []}")].concat();
        let meta = [&[0; 4][..], &boxed(b"keys", &keys), &boxed(b"ilst", &ilst)].concat();
        let wide = [&1u32.to_be_bytes()[..], b"mdat", &20u64.to_be_bytes(), &[7; 4]].concat();
        let moov = boxed(b"moov", &boxed(b"meta", &meta));
        let file = [boxed(b"ftyp", b"isom"), wide, moov].concat();
        assert_eq!(super::video_graph(&file), Some(serde_json::json!({"nodes": []})));
        for junk in [&b""[..], b"not a video", &file[..60], &[0; 40]] {
            assert_eq!(super::video_graph(junk), None);
        }
    }

    #[test]
    fn the_golden_pictures_give_their_graphs() {
        let want: serde_json::Value = serde_json::from_str(include_str!("../tests/golden/saved-graph.json")).unwrap();
        for (name, bytes) in [
            ("png", &include_bytes!("../tests/golden/saved.png")[..]),
            ("webp", &include_bytes!("../tests/golden/saved.webp")[..]),
            ("tif", &include_bytes!("../tests/golden/saved.tif")[..]),
        ] {
            assert_eq!(ext(bytes), name);
            let img = decode(bytes).unwrap();
            assert_eq!((img.width(), img.height()), (8, 8), "{name}");
            assert_eq!(graph(bytes).as_ref(), Some(&want), "{name}");
        }
    }

    #[test]
    fn a_jpeg_decodes_and_gives_its_graph() {
        let j = jpeg_with(r#"{"nodes":[{"id":1,"type":"LoadImage"}]}"#);
        let img = decode(&j).unwrap();
        assert_eq!((img.width(), img.height()), (40, 20));
        assert_eq!(graph(&j).unwrap()["nodes"][0]["type"], "LoadImage");
        assert_eq!(ext(&j), "jpg");
        assert!(graph(&jpeg_with("")).is_none());
    }

    #[test]
    fn every_kind_decodes() {
        let img = image::RgbaImage::from_fn(24, 16, |x, y| image::Rgba([x as u8 * 9, y as u8 * 14, 90, 200]));
        for (fmt, want) in [
            (ImageFormat::Png, "png"),
            (ImageFormat::Tiff, "tif"),
            (ImageFormat::Qoi, "qoi"),
            (ImageFormat::Gif, "gif"),
            (ImageFormat::Bmp, "bmp"),
            (ImageFormat::Tga, "tga"),
            (ImageFormat::WebP, "webp"),
        ] {
            let mut b = Vec::new();
            img.write_to(&mut std::io::Cursor::new(&mut b), fmt).unwrap();
            assert_eq!(ext(&b), want, "{fmt:?}");
            let d = decode(&b).unwrap();
            assert_eq!((d.width(), d.height()), (24, 16), "{fmt:?}");
        }
        let mut b = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .to_rgb8()
            .write_to(&mut std::io::Cursor::new(&mut b), ImageFormat::Pnm)
            .unwrap();
        assert_eq!(ext(&b), "pnm");
        assert!(decode(&b).is_some());
        assert!(decode(b"not a picture at all").is_none());
    }
}
