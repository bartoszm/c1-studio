//! An export written as an online zine: the book's pages as HTML, a spread at a time, to
//! page through in a browser (on a phone a page at a time, its captions below it).
//!
//! [`write`] takes the pages of an [`ExportDoc`], put side by side as the book opens
//! (`c1export::impose`), and writes them as one `index.html` with the pictures beside it in
//! `img/`, or as one file with the pictures inside ([`Form`]). Nothing is asked of another
//! site: it works from a folder, from a mail, from any web host.
//!
//! Each photo is cut to what its page shows and made as small as the screen needs: what a
//! frame hides of a photo does not go out, nor does anything of the original file
//! (location, camera). Texts are HTML, set in the book's styles, so a browser lays them out
//! as the book window does.
//!
//! Sharing ([`Sharing`]): the page's title and description, what a link to it shows in a
//! chat or a feed (Open Graph, with a picture of the book), its icon, and a rights line
//! under the pages.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use c1export::impose::{self, Imposition};
use c1export::{Align, ExportDoc, FontFile, Item, MmRect, PT_PER_MM, Page, Problem, TextRole, TextStyle, VAlign};
use image::RgbImage;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

const ZINE_CSS: &str = include_str!("assets/zine.css");
const ZINE_JS: &str = include_str!("assets/zine.js");

/// How a zine is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// `index.html` and its pictures, to put on a site.
    #[default]
    Folder,
    /// One `.html` with the pictures inside, to send.
    OneFile,
}

/// What a zine says of itself, and what a link to it shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sharing {
    /// The page's title; the book's name when empty.
    pub title: String,
    pub description: String,
    pub author: String,
    /// Shown under the pages: "© 2026 …".
    pub rights: String,
    /// Where the zine will be on the web, for a link's picture to be found (a link's card
    /// needs its picture's full address). Empty: the picture is named beside the page.
    pub address: String,
    /// The photo a link shows, by its key; the first photo of the book when none.
    pub picture: Option<String>,
}

/// A zine written: its files by their paths, the page first, and what was wrong.
pub struct Zine {
    pub files: Vec<(String, Vec<u8>)>,
    pub problems: Vec<Problem>,
}

/// The long edge of a page on the screen, in pixels: a page fills a large screen at this,
/// and a phone shows it sharp.
pub const PAGE_PX: f64 = 1600.0;
/// The size of a link's picture, as feeds and chats show it.
const LINK_PX: (u32, u32) = (1200, 630);
const QUALITY: u8 = 84;
/// What a JPEG of a photo comes to, in bytes a pixel, about: for what the window says.
const BYTES_PER_PX: f64 = 0.22;

/// Pixels a millimetre, for a page of `doc`.
fn px_per_mm(doc: &ExportDoc) -> f64 {
    let page = doc.pages.first().map_or(1.0, |p| p.trim.w.max(p.trim.h).max(1.0));
    PAGE_PX / page
}

/// The pixels each photo's long edge needs to be shown at its largest: what a final file
/// is made ready at.
pub fn needed(doc: &ExportDoc) -> HashMap<String, u32> {
    let ppmm = px_per_mm(doc);
    let mut out: HashMap<String, u32> = HashMap::new();
    for item in doc.pages.iter().flat_map(|p| &p.items) {
        if let Item::Image { key, photo, .. } = item {
            let px = (photo.w.max(photo.h) * ppmm).ceil() as u32;
            let at = out.entry(key.clone()).or_default();
            *at = (*at).max(px);
        }
    }
    out
}

/// About how many bytes the zine of `doc` comes to, written as `form`.
pub fn estimate(doc: &ExportDoc, form: Form) -> u64 {
    let ppmm = px_per_mm(doc);
    let pixels: f64 = doc
        .pages
        .iter()
        .flat_map(|p| p.items.iter().map(move |i| (p, i)))
        .filter_map(|(page, item)| match item {
            Item::Image { clip, photo, .. } => clip.within(photo).and_then(|c| c.within(&trimmed(page))),
            Item::Text { .. } => None,
        })
        .map(|c| c.w * ppmm * c.h * ppmm)
        .sum();
    let link = f64::from(LINK_PX.0 * LINK_PX.1);
    let bytes = (pixels + link) * BYTES_PER_PX + 20_000.0;
    match form {
        Form::Folder => bytes as u64,
        // Pictures inside a page are written in base 64: a third more.
        Form::OneFile => (bytes * 4.0 / 3.0) as u64,
    }
}

fn trimmed(page: &Page) -> MmRect {
    MmRect { x: 0.0, y: 0.0, w: page.trim.w, h: page.trim.h }
}

/// Writes `doc` as a zine.
///
/// `fonts`: font files it carries (beside the page, or in it as one file), for readers
/// without those fonts. `photo` gives a photo's picture by its key, as a JPEG or a PNG (none: it cannot be had,
/// and its frames stay empty, reported). `progress` is told how many pages of how many are
/// done before each, and stops the writing by answering false: then nothing is returned.
pub fn write(
    doc: &ExportDoc,
    sharing: &Sharing,
    form: Form,
    fonts: &[FontFile],
    photo: &mut dyn FnMut(&str) -> anyhow::Result<Option<Vec<u8>>>,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> anyhow::Result<Option<Zine>> {
    let ppmm = px_per_mm(doc);
    let mut pictures = Pictures { photo, last: None, lacking: HashSet::new(), problems: Vec::new() };
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut pages = Vec::with_capacity(doc.pages.len());
    for (at, page) in doc.pages.iter().enumerate() {
        if !progress(at, doc.pages.len() + 1) {
            return Ok(None);
        }
        let mut made = 0;
        let mut markup = String::new();
        for item in &page.items {
            match item {
                Item::Image { key, clip, photo: whole } => {
                    let Some(shown) = clip.within(whole).and_then(|c| c.within(&trimmed(page))) else { continue };
                    let Some(jpeg) = pictures.cut(key, whole, &shown, ppmm, page.number)? else { continue };
                    made += 1;
                    let name = format!("img/{:03}-{made}.jpg", at + 1);
                    let src = match form {
                        Form::Folder => name.clone(),
                        Form::OneFile => data_uri("image/jpeg", &jpeg),
                    };
                    let _ = write!(
                        markup,
                        "<img src=\"{}\" alt=\"\" loading=\"lazy\" decoding=\"async\" style=\"{}\">",
                        esc(&src),
                        place(&shown, page, true)
                    );
                    if form == Form::Folder {
                        files.push((name, jpeg));
                    }
                }
                Item::Text { text, role, at, align, valign, style } => {
                    let own = style.as_deref().map(|s| own_css(s, page.trim.w));
                    let _ = write!(markup, "{}", text_markup(text, *role, at, (*align, *valign), own.as_deref(), page));
                }
            }
        }
        pages.push(markup);
    }
    if !progress(doc.pages.len(), doc.pages.len() + 1) {
        return Ok(None);
    }
    let link = pictures.link(doc, sharing.picture.as_deref())?;
    let link_name = "link.jpg";
    let icon = link.as_ref().map(|(_, icon)| data_uri("image/jpeg", icon));
    let link_src = match (&link, form) {
        (Some((jpeg, _)), Form::Folder) => {
            let size = image::load_from_memory(jpeg).map(|i| (i.width(), i.height())).unwrap_or(LINK_PX);
            Some((absolute(&sharing.address, link_name), size))
        }
        _ => None,
    };
    let (faces, mut font_files) = font_faces(fonts, form);
    let html = page_html(
        doc,
        sharing,
        &pages,
        &faces,
        icon.as_deref(),
        link_src.as_ref().map(|(src, size)| (src.as_str(), *size)),
    );
    let mut out = vec![("index.html".to_owned(), html.into_bytes())];
    if let (Some((jpeg, _)), Form::Folder) = (link, form) {
        out.push((link_name.to_owned(), jpeg));
    }
    out.append(&mut files);
    out.append(&mut font_files);
    if !progress(doc.pages.len() + 1, doc.pages.len() + 1) {
        return Ok(None);
    }
    Ok(Some(Zine { files: out, problems: pictures.problems }))
}

/// The `@font-face` rules of the fonts a zine carries, and their files when beside the page.
fn font_faces(fonts: &[FontFile], form: Form) -> (String, Vec<(String, Vec<u8>)>) {
    let mut css = String::new();
    let mut files = Vec::new();
    for (i, f) in fonts.iter().enumerate() {
        let open_type = f.data.starts_with(b"OTTO");
        let (mime, ext) = if open_type { ("font/otf", "otf") } else { ("font/ttf", "ttf") };
        let slug: String =
            f.family.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
        let name = format!("fonts/{:02}-{slug}.{ext}", i + 1);
        let src = match form {
            Form::Folder => name.clone(),
            Form::OneFile => data_uri(mime, &f.data),
        };
        let weight =
            if f.weight.0 == f.weight.1 { f.weight.0.to_string() } else { format!("{} {}", f.weight.0, f.weight.1) };
        let family = f.family.replace(['"', '\\', '<', '{', '}', ';'], "");
        let _ = writeln!(
            css,
            "@font-face {{ font-family: \"{family}\"; src: url(\"{}\"); font-weight: {weight}; font-style: {}; font-display: swap; }}",
            esc(&src),
            if f.italic { "italic" } else { "normal" }
        );
        if form == Form::Folder {
            files.push((name, f.data.clone()));
        }
    }
    (css, files)
}

/// `name` at the web address `address`, or as it is beside the page when there is none.
fn absolute(address: &str, name: &str) -> String {
    let address = address.trim();
    if address.is_empty() {
        return name.to_owned();
    }
    let base = address.strip_suffix("index.html").unwrap_or(address);
    if base.ends_with('/') { format!("{base}{name}") } else { format!("{base}/{name}") }
}

/// The photos' pictures, read as they are asked for. Only the last is kept: a photo across
/// two pages is asked for twice in a row, and a book's photos are many and large. One that
/// cannot be had is said once, and not asked for again.
struct Pictures<'a> {
    photo: &'a mut dyn FnMut(&str) -> anyhow::Result<Option<Vec<u8>>>,
    last: Option<(String, RgbImage)>,
    lacking: HashSet<String>,
    problems: Vec<Problem>,
}

impl Pictures<'_> {
    fn get(&mut self, key: &str, page: Option<u32>) -> Option<&RgbImage> {
        if self.lacking.contains(key) {
            return None;
        }
        if self.last.as_ref().is_none_or(|(k, _)| k != key) {
            let read = match (self.photo)(key) {
                Ok(Some(bytes)) => image::load_from_memory(&bytes).map(|i| i.into_rgb8()).map_err(|e| e.to_string()),
                Ok(None) => Err("its picture cannot be had".to_owned()),
                Err(e) => Err(format!("{e:#}")),
            };
            match read {
                Ok(picture) => self.last = Some((key.to_owned(), picture)),
                Err(why) => {
                    self.problems.push(Problem::warning(page, format!("The photo {key} is left out: {why}")));
                    self.lacking.insert(key.to_owned());
                    return None;
                }
            }
        }
        self.last.as_ref().map(|(_, picture)| picture)
    }

    /// The part `shown` (mm, on its page) of the photo `key` placed whole at `whole`, as a
    /// JPEG at `ppmm` pixels a millimetre, never larger than its picture has.
    fn cut(
        &mut self,
        key: &str,
        whole: &MmRect,
        shown: &MmRect,
        ppmm: f64,
        page: Option<u32>,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        let Some(picture) = self.get(key, page) else { return Ok(None) };
        let at = covering(picture.dimensions(), whole);
        let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
        let x0 = ((shown.x - at.x) / at.w * w).clamp(0.0, w);
        let y0 = ((shown.y - at.y) / at.h * h).clamp(0.0, h);
        let x1 = ((shown.right() - at.x) / at.w * w).clamp(0.0, w);
        let y1 = ((shown.bottom() - at.y) / at.h * h).clamp(0.0, h);
        let (cw, ch) = ((x1 - x0).round() as u32, (y1 - y0).round() as u32);
        if cw == 0 || ch == 0 {
            return Ok(None);
        }
        let part = image::imageops::crop_imm(picture, x0.round() as u32, y0.round() as u32, cw, ch).to_image();
        let want = ((shown.w * ppmm).round() as u32).max(1);
        let part = if want < cw {
            let th = ((f64::from(ch) * f64::from(want) / f64::from(cw)).round() as u32).max(1);
            image::imageops::resize(&part, want, th, FilterType::Lanczos3)
        } else {
            part
        };
        Ok(Some(c1image::encode_jpeg(&part, QUALITY)))
    }

    /// The picture a link to the zine shows (`key`'s photo, or the book's first that can be
    /// had), cut to a link's shape, and a small square of it for the page's icon. Only what
    /// the book shows of the photo is taken: the part one page shows (the largest), with the
    /// part beside it on the facing page where the two meet.
    fn link(&mut self, doc: &ExportDoc, key: Option<&str>) -> anyhow::Result<Option<(Vec<u8>, Vec<u8>)>> {
        let mut keys: Vec<&str> = Vec::new();
        for item in doc.pages.iter().flat_map(|p| &p.items) {
            if let Item::Image { key, .. } = item
                && !keys.contains(&key.as_str())
            {
                keys.push(key);
            }
        }
        let chosen = key.filter(|k| keys.contains(k));
        for key in chosen.into_iter().chain(keys.iter().copied()) {
            if self.lacking.contains(key) {
                continue;
            }
            let Some(picture) = self.get(key, None) else { continue };
            let Some(shown) = shown_of(doc, key, picture.dimensions()) else { continue };
            let part = image::imageops::crop_imm(picture, shown.0, shown.1, shown.2, shown.3).to_image();
            let link = cover_cut(&part, LINK_PX);
            let icon = cover_cut(&part, (64, 64));
            return Ok(Some((c1image::encode_jpeg(&link, QUALITY), c1image::encode_jpeg(&icon, QUALITY))));
        }
        Ok(None)
    }
}

/// The part of the photo `key` (a picture of `size` pixels) the book shows, in its pixels
/// (x, y, w, h): where it is shown largest, joined with any other place that makes one
/// rectangle with it (the two halves of a spread). None when no page shows any of it.
fn shown_of(doc: &ExportDoc, key: &str, size: (u32, u32)) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    let mut parts: Vec<[f64; 4]> = Vec::new();
    for page in &doc.pages {
        for item in &page.items {
            let Item::Image { key: k, clip, photo: whole } = item else { continue };
            if k != key {
                continue;
            }
            let Some(shown) = clip.within(whole).and_then(|c| c.within(&trimmed(page))) else { continue };
            let at = covering(size, whole);
            let x0 = ((shown.x - at.x) / at.w * w).clamp(0.0, w);
            let y0 = ((shown.y - at.y) / at.h * h).clamp(0.0, h);
            let x1 = ((shown.right() - at.x) / at.w * w).clamp(0.0, w);
            let y1 = ((shown.bottom() - at.y) / at.h * h).clamp(0.0, h);
            if x1 - x0 >= 1.0 && y1 - y0 >= 1.0 {
                parts.push([x0, y0, x1, y1]);
            }
        }
    }
    let area = |r: &[f64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    parts.sort_by(|a, b| area(b).total_cmp(&area(a)));
    let mut cur = *parts.first()?;
    let mut grown = true;
    while grown {
        grown = false;
        for r in &parts {
            let joined = [cur[0].min(r[0]), cur[1].min(r[1]), cur[2].max(r[2]), cur[3].max(r[3])];
            let common =
                (cur[2].min(r[2]) - cur[0].max(r[0])).max(0.0) * (cur[3].min(r[3]) - cur[1].max(r[1])).max(0.0);
            // Joined only when the two cover the whole of their bounding box.
            if area(&joined) > area(&cur) + 0.5 && area(&joined) <= area(&cur) + area(r) - common + 1.0 {
                cur = joined;
                grown = true;
            }
        }
    }
    let (x, y) = ((cur[0].round() as u32).min(size.0 - 1), (cur[1].round() as u32).min(size.1 - 1));
    let pw = (cur[2].round() as u32).saturating_sub(x).clamp(1, size.0 - x);
    let ph = (cur[3].round() as u32).saturating_sub(y).clamp(1, size.1 - y);
    Some((x, y, pw, ph))
}

/// The middle of `picture` in the shape of `size`, at most that large.
fn cover_cut(picture: &RgbImage, (tw, th): (u32, u32)) -> RgbImage {
    let (w, h) = (f64::from(picture.width()), f64::from(picture.height()));
    let want = f64::from(tw) / f64::from(th);
    let (cw, ch) = if w / h > want { (h * want, h) } else { (w, w / want) };
    let (x, y) = (((w - cw) / 2.0).round() as u32, ((h - ch) / 2.0).round() as u32);
    let part =
        image::imageops::crop_imm(picture, x, y, (cw.round() as u32).max(1), (ch.round() as u32).max(1)).to_image();
    if part.width() > tw { image::imageops::resize(&part, tw, th, FilterType::Lanczos3) } else { part }
}

/// Where a picture of `(w, h)` pixels goes to cover `place` whole, its middle in the
/// middle: as a PDF draws it.
fn covering((w, h): (u32, u32), place: &MmRect) -> MmRect {
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let scale = (place.w / w).max(place.h / h);
    let (w, h) = (w * scale, h * scale);
    MmRect { x: place.x + (place.w - w) / 2.0, y: place.y + (place.h - h) / 2.0, w, h }
}

/// `text` as the content of an element or of a quoted attribute.
pub(crate) fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// A share in percent, as CSS writes it.
fn pct(v: f64, of: f64) -> String {
    let text = format!("{:.4}", v / of.max(1e-9) * 100.0);
    format!("{}%", text.trim_end_matches('0').trim_end_matches('.'))
}

/// Where `r` is on `page`, in shares of the page.
fn place(r: &MmRect, page: &Page, height: bool) -> String {
    let (w, h) = (page.trim.w, page.trim.h);
    let mut style = format!("left:{};top:{};width:{}", pct(r.x, w), pct(r.y, h), pct(r.w, w));
    if height {
        let _ = write!(style, ";height:{}", pct(r.h, h));
    }
    style
}

fn role_class(role: TextRole) -> &'static str {
    match role {
        TextRole::Title => "title",
        TextRole::Text => "text",
        TextRole::Caption => "cap",
        TextRole::Added => "added",
        TextRole::Folio => "folio",
    }
}

/// A text's own style, as CSS declarations set on it.
fn own_css(style: &TextStyle, page_w: f64) -> String {
    let size = style.size_pt / PT_PER_MM / page_w.max(1.0) * 100.0;
    let [r, g, b] = style.colour;
    format!(
        "font-family:{}, serif;font-size:{size:.4}cqw;line-height:{:.3};color:rgb({r} {g} {b}){}",
        families_css(style).replace('"', "'"),
        style.leading,
        face_css(style, true)
    )
}

/// A style's weight, slant, letter spacing and capitals as CSS declarations, each after a
/// `;`. `all`: every one (a text's own look, over its kind's); else none for what is as the
/// browser sets it anyway.
fn face_css(style: &TextStyle, all: bool) -> String {
    let mut out = String::new();
    if all || style.weight != 400 {
        let _ = write!(out, ";font-weight:{}", style.weight);
    }
    if all || style.italic {
        out.push_str(if style.italic { ";font-style:italic" } else { ";font-style:normal" });
    }
    if all || style.tracking != 0.0 {
        let _ = write!(out, ";letter-spacing:{:.3}em", style.tracking / 1000.0);
    }
    if all || style.upper {
        out.push_str(if style.upper { ";text-transform:uppercase" } else { ";text-transform:none" });
    }
    match style.back {
        Some([r, g, b, a]) => {
            let _ = write!(out, ";background:rgb({r} {g} {b} / {:.3})", f64::from(a) / 255.0);
        }
        None if all => out.push_str(";background:none"),
        None => {}
    }
    out
}

fn text_markup(
    text: &str,
    role: TextRole,
    at: &MmRect,
    (align, valign): (Align, VAlign),
    own: Option<&str>,
    page: &Page,
) -> String {
    let align = match align {
        Align::Start => "start",
        Align::Centre => "center",
        Align::End => "end",
        Align::Justify => "justify",
    };
    let valign = match valign {
        VAlign::Top => "flex-start",
        VAlign::Middle => "center",
        VAlign::Bottom => "flex-end",
    };
    // A caption has no frame to fit: it runs down from where it starts.
    let height = role != TextRole::Caption;
    format!(
        "<div class=\"tx {}\" style=\"{};text-align:{align};justify-content:{valign}{}\"><span>{}</span></div>",
        role_class(role),
        place(at, page, height),
        own.map(|o| format!(";{}", esc(o))).unwrap_or_default(),
        esc(text)
    )
}

/// How a role's texts are set: their size in hundredths of the page's width.
fn style_css(role: TextRole, style: &TextStyle, page_w: f64) -> String {
    let size = style.size_pt / PT_PER_MM / page_w.max(1.0) * 100.0;
    let [r, g, b] = style.colour;
    format!(
        ".tx.{} {{ font-family: {}, serif; font-size: {size:.4}cqw; line-height: {:.3}; color: rgb({r} {g} {b}){}; }}\n",
        role_class(role),
        families_css(style),
        style.leading,
        face_css(style, false).replace(';', "; ").replace(':', ": ")
    )
}

/// A style's fonts as a CSS list, each name quoted, with what could end the quote or the
/// style taken out.
fn families_css(style: &TextStyle) -> String {
    let families: Vec<String> =
        style.families.iter().map(|f| format!("\"{}\"", f.replace(['"', '\\', '<', '{', '}', ';'], ""))).collect();
    families.join(", ")
}

/// The captions of a page, as plain text: what a phone shows under it.
fn captions(page: &Page) -> Vec<&str> {
    page.items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, role: TextRole::Caption, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The page: `link` is where a link's picture is, and its size.
fn page_html(
    doc: &ExportDoc,
    sharing: &Sharing,
    pages: &[String],
    faces: &str,
    icon: Option<&str>,
    link: Option<(&str, (u32, u32))>,
) -> String {
    let title = Some(sharing.title.trim()).filter(|t| !t.is_empty()).unwrap_or(doc.title.as_str());
    let title = if title.is_empty() { "Book" } else { title };
    let description = sharing.description.trim();
    let (page_w, page_h) = doc.pages.first().map_or((148.0, 210.0), |p| (p.trim.w, p.trim.h));
    let mut out = String::new();
    let _ = writeln!(out, "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">");
    let _ = writeln!(out, "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    let _ = writeln!(out, "<title>{}</title>", esc(title));
    let _ = writeln!(out, "<meta name=\"generator\" content=\"C1 Studio\">");
    if !description.is_empty() {
        let _ = writeln!(out, "<meta name=\"description\" content=\"{}\">", esc(description));
    }
    if !sharing.author.trim().is_empty() {
        let _ = writeln!(out, "<meta name=\"author\" content=\"{}\">", esc(sharing.author.trim()));
    }
    let _ = writeln!(out, "<meta property=\"og:type\" content=\"website\">");
    let _ = writeln!(out, "<meta property=\"og:title\" content=\"{}\">", esc(title));
    if !description.is_empty() {
        let _ = writeln!(out, "<meta property=\"og:description\" content=\"{}\">", esc(description));
    }
    if !sharing.address.trim().is_empty() {
        let _ = writeln!(out, "<meta property=\"og:url\" content=\"{}\">", esc(sharing.address.trim()));
    }
    if let Some((link, (w, h))) = link {
        let _ = writeln!(out, "<meta property=\"og:image\" content=\"{}\">", esc(link));
        let _ = writeln!(out, "<meta property=\"og:image:width\" content=\"{w}\">");
        let _ = writeln!(out, "<meta property=\"og:image:height\" content=\"{h}\">");
        let _ = writeln!(out, "<meta name=\"twitter:card\" content=\"summary_large_image\">");
    }
    if let Some(icon) = icon {
        let _ = writeln!(out, "<link rel=\"icon\" href=\"{}\">", esc(icon));
    }
    out.push_str("<style>\n");
    out.push_str(faces);
    out.push_str(ZINE_CSS);
    let styles = &doc.styles;
    for role in [TextRole::Title, TextRole::Text, TextRole::Caption, TextRole::Added, TextRole::Folio] {
        out.push_str(&style_css(role, styles.of(role), page_w));
    }
    // Below the page on a phone, on the dark ground: the captions' font, light letters.
    let _ = writeln!(out, ".caps {{ font-family: {}, serif; }}", families_css(&styles.caption));
    out.push_str("</style>\n</head>\n");
    let rtl = doc.binding == c1export::Binding::Right;
    let _ = writeln!(
        out,
        "<body data-pages=\"{}\" data-binding=\"{}\" style=\"--one:{:.5};--two:{:.5}\">",
        doc.pages.len(),
        if rtl { "right" } else { "left" },
        page_w / page_h,
        2.0 * page_w / page_h
    );
    out.push_str("<main id=\"stage\" aria-label=\"Pages\">\n");
    for sheet in impose::sheets(doc, Imposition::Spreads) {
        out.push_str("<div class=\"sp\">");
        for placed in &sheet.placed {
            let Some(page) = doc.pages.get(placed.page) else { continue };
            let side = if placed.x > 0.0 { "r" } else { "l" };
            let label = match page.number {
                Some(n) => format!(" aria-label=\"Page {n}\""),
                None if page.cover => " aria-label=\"Cover\"".to_owned(),
                None => String::new(),
            };
            let _ = write!(out, "<section class=\"pg {side}\" data-i=\"{}\"{label}>", placed.page);
            out.push_str(&pages[placed.page]);
            out.push_str("</section>");
        }
        out.push_str("</div>\n");
    }
    out.push_str("</main>\n<div id=\"below\">");
    for (at, page) in doc.pages.iter().enumerate() {
        let caps = captions(page);
        if caps.is_empty() {
            continue;
        }
        let _ = write!(out, "<div class=\"caps\" data-i=\"{at}\">");
        for cap in caps {
            let _ = write!(out, "<p>{}</p>", esc(cap));
        }
        out.push_str("</div>");
    }
    out.push_str("</div>\n<nav id=\"bar\">");
    if !sharing.rights.trim().is_empty() {
        let _ = write!(out, "<span id=\"rights\">{}</span>", esc(sharing.rights.trim()));
    }
    out.push_str("<button id=\"prev\" aria-label=\"Previous\">\u{2039}</button><span id=\"count\" aria-live=\"polite\"></span><button id=\"next\" aria-label=\"Next\">\u{203a}</button></nav>\n");
    let _ = write!(out, "<script>\n{ZINE_JS}</script>\n</body>\n</html>\n");
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn data_uri(mime: &str, bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + mime.len() + 16);
    let _ = write!(out, "data:{mime};base64,");
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// What a folder holds when a zine was exported to it: whose, and which files are its, so
/// that a new export takes away only those.
pub const MARKER: &str = "c1-export.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Marker {
    /// The book's id.
    book: String,
    title: String,
    files: Vec<String>,
}

impl Zine {
    /// Writes the zine into `dir` for the book `book` (its id) named `title`. The folder must
    /// be missing, empty, or hold this book's export: a new export takes the files of the
    /// last away and leaves any of the user's own.
    pub fn save_folder(&self, dir: &Path, book: &str, title: &str) -> anyhow::Result<()> {
        let old = holds(dir, book)?;
        std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
        let new: Vec<&str> = self.files.iter().map(|(n, _)| n.as_str()).collect();
        let marker = |files: Vec<String>| -> anyhow::Result<()> {
            let marker = Marker { book: book.to_owned(), title: title.to_owned(), files };
            save(&dir.join(MARKER), &serde_json::to_vec_pretty(&marker)?)
        };
        // First the marker names the old files and the new: a write that fails part way
        // leaves a folder this book can be exported to again.
        let mut both = old.clone();
        both.extend(new.iter().map(|n| (*n).to_owned()).filter(|n| !old.contains(n)));
        marker(both)?;
        // The pictures before the page, so the page never names one not there yet; the old
        // files go only once the new are all written.
        for (name, bytes) in self.files.iter().rev() {
            save(&dir.join(name), bytes)?;
        }
        for name in old.iter().filter(|n| !new.contains(&n.as_str())) {
            let path = dir.join(name);
            if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) {
                std::fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
            }
        }
        for sub in ["img", "fonts"] {
            let sub = dir.join(sub);
            if std::fs::read_dir(&sub).is_ok_and(|mut d| d.next().is_none()) {
                let _ = std::fs::remove_dir(&sub);
            }
        }
        marker(new.iter().map(|n| (*n).to_owned()).collect())
    }

    /// Writes the zine as one file, `path`: it must have been written as [`Form::OneFile`].
    pub fn save_file(&self, path: &Path) -> anyhow::Result<()> {
        let [(_, html)] = self.files.as_slice() else { bail!("a zine of several files is saved to a folder") };
        save(path, html)
    }

    /// How many bytes it comes to.
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|(_, b)| b.len() as u64).sum()
    }
}

/// Whether a zine of the book `book` (its id) can be written into `dir`: an error that says
/// why not. Asked before a long export, so that it does not fail at the end.
pub fn check_folder(dir: &Path, book: &str) -> anyhow::Result<()> {
    holds(dir, book).map(|_| ())
}

/// The files of the export `dir` holds of the book `book`: none when it is missing or
/// empty. A folder with other files in it, or another book's export, is not written to.
fn holds(dir: &Path, book: &str) -> anyhow::Result<Vec<String>> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(Vec::new()) };
    if entries.count() == 0 {
        return Ok(Vec::new());
    }
    let marker = std::fs::read(dir.join(MARKER)).ok().and_then(|b| serde_json::from_slice::<Marker>(&b).ok());
    let Some(marker) = marker.filter(|m| !m.book.is_empty()) else {
        bail!("{} is not empty: choose an empty folder, or one this book was exported to", dir.display());
    };
    if marker.book != book {
        let whose = if marker.title.is_empty() { "another book".to_owned() } else { format!("“{}”", marker.title) };
        bail!("{} holds the export of {whose}: choose another folder", dir.display());
    }
    // Only plain paths inside the folder: a marker is a file anyone could have changed.
    Ok(marker
        .files
        .into_iter()
        .filter(|n| {
            let p = Path::new(n);
            !n.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_))) && n != MARKER
        })
        .collect())
}

/// Writes `bytes` as `path` whole or not at all: beside it first, then moved over it.
fn save(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("making {}", parent.display()))?;
    }
    let Some(name) = path.file_name() else { bail!("{} is no file", path.display()) };
    let mut beside = name.to_os_string();
    beside.push(".part");
    let part: PathBuf = path.with_file_name(beside);
    let saved = std::fs::write(&part, bytes).with_context(|| format!("writing {}", part.display())).and_then(|()| {
        std::fs::rename(&part, path)
            .map_err(|e| anyhow!("{} could not be written (is it open in another program?): {e}", path.display()))
    });
    if saved.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    saved
}
