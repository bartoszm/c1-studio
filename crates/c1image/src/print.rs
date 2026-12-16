//! A photo's final file (a JPEG, TIFF or PNG exported for print) as a PDF takes it.
//!
//! A JPEG goes in as it is, its colour profile with it, unless it must change: turned by
//! its EXIF orientation (a PDF does not read it), made RGB from CMYK, or made smaller where
//! it has far more pixels than the print needs. A TIFF or PNG becomes a JPEG, its profile
//! kept. What is changed is said ([`Printable::notes`]).

use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageReader, RgbImage};

use crate::{Result, decode_err, io_err};

/// The quality a final file is written with when it has to be written again.
const QUALITY: u8 = 92;

/// A file with more than this many times the pixels a print needs (on its long edge) is
/// made smaller: it would only make the PDF heavier.
const FAR_ABOVE: f64 = 1.5;

/// A final file as it goes into a PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct Printable {
    /// A JPEG.
    pub jpeg: Vec<u8>,
    /// Its width and height in pixels.
    pub size: (u32, u32),
    /// What was done to it, in words for the user: none for a JPEG taken as it is.
    pub notes: Vec<String>,
}

/// The width and height of the picture in the file at `path`, turned as its EXIF
/// orientation says. Only the header is read.
pub fn final_size(path: &Path) -> Result<(u32, u32)> {
    let mut decoder = ImageReader::open(path)
        .map_err(io_err(path))?
        .with_guessed_format()
        .map_err(io_err(path))?
        .into_decoder()
        .map_err(|e| decode_err(path, e))?;
    let (w, h) = decoder.dimensions();
    let turned = matches!(
        decoder.orientation().unwrap_or(Orientation::NoTransforms),
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
    );
    Ok(if turned { (h, w) } else { (w, h) })
}

/// The picture in the file at `path`, turned as its EXIF orientation says, its longer edge
/// at most `edge`: to look at it, or to measure it.
pub fn final_small(path: &Path, edge: u32) -> Result<RgbImage> {
    let (image, _) = decode(&std::fs::read(path).map_err(io_err(path))?, path)?;
    Ok(crate::fit(flattened(image), edge))
}

/// The file at `path` as a PDF takes it, its longer edge at most `long_edge` pixels where
/// it has far more than that (none: as large as it is).
pub fn printable(path: &Path, long_edge: Option<u32>) -> Result<Printable> {
    let bytes = std::fs::read(path).map_err(io_err(path))?;
    let jpeg = bytes.starts_with(&[0xff, 0xd8]);
    let components = if jpeg { jpeg_components(&bytes) } else { None };
    let cmyk = components == Some(4);
    let size = final_size(path)?;
    let too_large = long_edge.is_some_and(|edge| f64::from(size.0.max(size.1)) > FAR_ABOVE * f64::from(edge));
    if jpeg && !cmyk && !too_large && stored_upright(&bytes, path)? {
        return Ok(Printable { jpeg: bytes, size, notes: Vec::new() });
    }
    let (image, icc) = decode(&bytes, path)?;
    let mut notes = Vec::new();
    if cmyk {
        notes.push("made RGB from CMYK: its colours may look different".to_owned());
    } else if !jpeg {
        notes.push("made a JPEG".to_owned());
    }
    let mut pixels = flattened(image);
    if let Some(edge) = long_edge.filter(|_| too_large) {
        let (w, h) = pixels.dimensions();
        let scale = f64::from(edge) / f64::from(w.max(h));
        let side = |n: u32| ((f64::from(n) * scale).round() as u32).max(1);
        pixels = image::imageops::resize(&pixels, side(w), side(h), FilterType::Lanczos3);
        notes.push(format!("made smaller, from {} × {} to {} × {} pixels", w, h, pixels.width(), pixels.height()));
    }
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, QUALITY);
    // A CMYK profile no longer fits pixels made RGB.
    if let Some(icc) = icc.filter(|_| !cmyk) {
        let _ = encoder.set_icc_profile(icc);
    }
    encoder
        .write_image(pixels.as_raw(), pixels.width(), pixels.height(), image::ExtendedColorType::Rgb8)
        .map_err(|e| decode_err(path, e))?;
    Ok(Printable { jpeg: out, size: pixels.dimensions(), notes })
}

/// The picture's pixels, a see-through part on white as on paper.
fn flattened(image: DynamicImage) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let rgba = image.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let over = |c: u8| ((u16::from(c) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8;
        image::Rgb([over(r), over(g), over(b)])
    })
}

/// The picture in `bytes`, turned upright, and its colour profile. A large file is read
/// whole: a final file may be larger than a picture is usually let be.
fn decode(bytes: &[u8], path: &Path) -> Result<(DynamicImage, Option<Vec<u8>>)> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(io_err(path))?;
    reader.no_limits();
    let mut decoder = reader.into_decoder().map_err(|e| decode_err(path, e))?;
    let icc = decoder.icc_profile().ok().flatten();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| decode_err(path, e))?;
    image.apply_orientation(orientation);
    Ok((image, icc))
}

/// Whether the JPEG in `bytes` is stored as it is to be seen (no EXIF turn).
fn stored_upright(bytes: &[u8], path: &Path) -> Result<bool> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(io_err(path))?
        .into_decoder()
        .map_err(|e| decode_err(path, e))?;
    Ok(decoder.orientation().unwrap_or(Orientation::NoTransforms) == Orientation::NoTransforms)
}

/// How many colour components the JPEG in `bytes` has (1 grey, 3 colour, 4 CMYK), read
/// from its frame header.
fn jpeg_components(bytes: &[u8]) -> Option<u8> {
    let mut at = 2;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xff {
            return None;
        }
        let marker = bytes[at + 1];
        if marker == 0xff {
            at += 1;
            continue;
        }
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        // A start of frame (not DHT, JPG or DAC, which share the range).
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            return bytes.get(at + 9).copied();
        }
        if marker == 0xda {
            return None;
        }
        at += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 255 / w) as u8, (y * 255 / h) as u8, 90]))
    }

    /// A JPEG of `image`, with `icc` as its profile.
    fn jpeg_of(image: &RgbImage, icc: Option<&[u8]>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut out, 90);
        if let Some(icc) = icc {
            encoder.set_icc_profile(icc.to_vec()).unwrap();
        }
        encoder.write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgb8).unwrap();
        out
    }

    /// `jpeg` with an EXIF block saying it is to be turned (6: a quarter clockwise).
    fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
        let mut tiff = b"MM\x00\x2a\x00\x00\x00\x08\x00\x01".to_vec();
        tiff.extend([0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01]);
        tiff.extend(orientation.to_be_bytes());
        tiff.extend([0, 0, 0, 0, 0, 0]);
        let mut app1 = b"Exif\x00\x00".to_vec();
        app1.extend(tiff);
        let mut out = jpeg[..2].to_vec();
        out.extend([0xff, 0xe1]);
        out.extend(((app1.len() + 2) as u16).to_be_bytes());
        out.extend(app1);
        out.extend(&jpeg[2..]);
        out
    }

    /// A made-up colour profile: what is checked is that it comes through.
    const ICC: &[u8] = b"a profile, as far as these tests care";

    fn icc_of(jpeg: &[u8]) -> Option<Vec<u8>> {
        let mut decoder = ImageReader::new(Cursor::new(jpeg)).with_guessed_format().unwrap().into_decoder().unwrap();
        decoder.icc_profile().unwrap()
    }

    #[test]
    fn a_jpeg_that_needs_nothing_goes_in_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("DSCF0001.jpg");
        let bytes = jpeg_of(&gradient(300, 200), Some(ICC));
        std::fs::write(&path, &bytes).unwrap();
        let out = printable(&path, Some(250)).unwrap();
        assert_eq!(out.jpeg, bytes, "not written again");
        assert_eq!((out.size, out.notes.len()), ((300, 200), 0));
        assert_eq!(jpeg_components(&bytes), Some(3));
    }

    #[test]
    fn one_far_larger_than_needed_is_made_smaller_and_keeps_its_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.jpg");
        std::fs::write(&path, jpeg_of(&gradient(600, 400), Some(ICC))).unwrap();
        let out = printable(&path, Some(300)).unwrap();
        assert_eq!(out.size, (300, 200));
        assert!(out.notes[0].contains("smaller"), "{:?}", out.notes);
        assert_eq!(icc_of(&out.jpeg).as_deref(), Some(ICC));
        // As large as it is: nothing to make smaller.
        assert_eq!(printable(&path, None).unwrap().size, (600, 400));
    }

    #[test]
    fn a_turned_jpeg_is_put_upright() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("turned.jpg");
        std::fs::write(&path, with_orientation(&jpeg_of(&gradient(60, 40), None), 6)).unwrap();
        assert_eq!(final_size(&path).unwrap(), (40, 60));
        let out = printable(&path, None).unwrap();
        assert_eq!(out.size, (40, 60));
        let decoded = image::load_from_memory(&out.jpeg).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (40, 60), "upright without EXIF to read");
        assert_eq!(final_small(&path, 30).unwrap().dimensions(), (20, 30));
    }

    #[test]
    fn a_tiff_of_16_bits_and_a_png_become_jpegs() {
        let dir = tempfile::tempdir().unwrap();
        let deep = image::ImageBuffer::<image::Rgb<u16>, _>::from_fn(80, 50, |x, y| {
            image::Rgb([(x * 800) as u16, (y * 1300) as u16, 40_000])
        });
        let tiff = dir.path().join("DSCF0002 final.tif");
        deep.save(&tiff).unwrap();
        let png = dir.path().join("DSCF0003.png");
        gradient(80, 50).save(&png).unwrap();
        for path in [tiff.clone(), png] {
            let out = printable(&path, None).unwrap();
            assert!(out.jpeg.starts_with(&[0xff, 0xd8]), "{}", path.display());
            assert_eq!(out.size, (80, 50));
            assert_eq!(out.notes, ["made a JPEG"]);
            let back = image::load_from_memory(&out.jpeg).unwrap().into_rgb8();
            let px = back.get_pixel(70, 40).0;
            let want = if path.extension().unwrap() == "tif" {
                deep.get_pixel(70, 40).0.map(|v| (v / 257) as u8)
            } else {
                gradient(80, 50).get_pixel(70, 40).0
            };
            assert!(px.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 12), "{px:?} {want:?}");
        }
    }

    #[test]
    fn a_see_through_png_is_put_on_white() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("DSCF0004.png");
        image::RgbaImage::from_fn(20, 10, |x, _| image::Rgba([0, 0, 0, if x < 10 { 0 } else { 255 }]))
            .save(&path)
            .unwrap();
        let back = image::load_from_memory(&printable(&path, None).unwrap().jpeg).unwrap().into_rgb8();
        assert!(back.get_pixel(2, 5).0.iter().all(|c| *c > 240), "clear: white, {:?}", back.get_pixel(2, 5));
        assert!(back.get_pixel(17, 5).0.iter().all(|c| *c < 15), "solid: black");
    }

    #[test]
    fn the_components_of_a_jpeg_are_read_from_its_frame() {
        assert_eq!(jpeg_components(b"\xff\xd8\xff\xc0\x00\x11\x08\x00\x10\x00\x10\x04"), Some(4));
        assert_eq!(jpeg_components(b"\xff\xd8\xff\xe0\x00\x04ab\xff\xc2\x00\x0b\x08\x00\x10\x00\x10\x01"), Some(1));
        assert_eq!(jpeg_components(b"\xff\xd8\xff\xda\x00\x04"), None);
        assert_eq!(jpeg_components(b"not one"), None);
    }
}
