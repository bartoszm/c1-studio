//! Texts laid out: lines broken to a width, each letter in a font the machine has.
//!
//! The book window lets the browser do this, in Georgia. Here parley does, in the first of
//! the style's families the machine has, going on to any serif and, letter by letter, to a
//! font that has the letter (Japanese in a book set in a Latin font). The two break lines
//! by the same rules but not with the same numbers, so a long text may break elsewhere
//! than the window shows: [`Set::overflow`] says when it no longer fits.

use std::borrow::Cow;
use std::collections::HashMap;

use c1export::{Align, ExportDoc, Item, MmRect, PT_PER_MM, TextRole, TextStyle, VAlign};
use krilla::geom::{Point, Transform};
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph, Tag};
use parley::style::{
    FontFamily, FontFamilyName, FontStyle, FontWeight, GenericFamily, LineHeight, OverflowWrap, StyleProperty,
};
use parley::{BreakReason, FontContext, Layout, LayoutContext};

/// A font given to the file: its data, its index in a collection, and the instance of a
/// variable font (each axis' tag and value, as bits).
type FontKey = (u64, u32, Vec<([u8; 4], u32)>);

/// What lays texts out: the machine's fonts, read once, and those already given to the file.
pub struct Setter {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    used: HashMap<FontKey, Option<Font>>,
}

/// A text laid out, in points.
pub struct Set {
    layout: Layout<()>,
    /// The width it was broken to.
    width: f32,
    pub height: f32,
    /// How many of its letters no font has.
    pub missing: usize,
}

impl Default for Setter {
    fn default() -> Self {
        Self::new()
    }
}

impl Set {
    /// How many lines it is set on.
    pub fn lines(&self) -> usize {
        self.layout.lines().count()
    }
}

impl Setter {
    pub fn new() -> Self {
        Self { fonts: FontContext::new(), layouts: LayoutContext::new(), used: HashMap::new() }
    }

    /// `text` in `style`, its lines no wider than `width_mm`; a word too long for a line
    /// broken where it reaches the end (as the book window breaks it).
    pub fn set(&mut self, text: &str, style: &TextStyle, width_mm: f64) -> Set {
        self.set_wrapped(text, style, width_mm, OverflowWrap::Anywhere)
    }

    /// `text` set as [`Setter::set`] sets it, a word too long for a line broken or not as `wrap` says.
    fn set_wrapped(&mut self, text: &str, style: &TextStyle, width_mm: f64, wrap: OverflowWrap) -> Set {
        let width = (width_mm * PT_PER_MM) as f32;
        let mut families: Vec<FontFamilyName<'static>> =
            style.families.iter().map(|f| FontFamilyName::Named(Cow::Owned(f.clone()))).collect();
        families.push(FontFamilyName::Generic(GenericFamily::Serif));
        let mut builder = self.layouts.ranged_builder(&mut self.fonts, text, 1.0, false);
        builder.push_default(StyleProperty::FontFamily(FontFamily::List(Cow::Owned(families))));
        builder.push_default(StyleProperty::FontSize(style.size_pt as f32));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(style.leading as f32)));
        builder.push_default(StyleProperty::OverflowWrap(wrap));
        builder.push_default(StyleProperty::FontWeight(FontWeight::new(f32::from(style.weight))));
        if style.italic {
            builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
        }
        if style.tracking != 0.0 {
            builder.push_default(StyleProperty::LetterSpacing((style.tracking / 1000.0 * style.size_pt) as f32));
        }
        let mut layout: Layout<()> = builder.build(text);
        layout.break_all_lines(Some(width.max(1.0)));
        let missing = layout
            .lines()
            .flat_map(|line| line.runs().collect::<Vec<_>>())
            .flat_map(|run| run.visual_clusters().flat_map(|c| c.glyphs().collect::<Vec<_>>()).collect::<Vec<_>>())
            .filter(|g| g.id == 0)
            .count();
        Set { height: layout.height(), layout, width, missing }
    }

    /// Draws `set` in the frame `at` (mm, on the surface as it is moved now), in `colour`,
    /// placed across and down the frame as `(align, valign)` says.
    pub fn draw(
        &mut self,
        surface: &mut Surface<'_>,
        set: &Set,
        text: &str,
        at: &MmRect,
        (align, valign): (Align, VAlign),
        colour: [u8; 3],
    ) {
        let [r, g, b] = colour;
        surface.set_fill(Some(Fill {
            paint: krilla::color::rgb::Color::new(r, g, b).into(),
            opacity: NormalizedF32::ONE,
            rule: Default::default(),
        }));
        let (left, top) = ((at.x * PT_PER_MM) as f32, (at.y * PT_PER_MM) as f32);
        let room = (at.h * PT_PER_MM) as f32 - set.height;
        let top = top
            + match valign {
                VAlign::Top => 0.0,
                VAlign::Middle => room / 2.0,
                VAlign::Bottom => room,
            };
        for line in set.layout.lines() {
            let metrics = line.metrics();
            let free = set.width - (metrics.advance - metrics.hanging_advance);
            let mut x = left
                + match align {
                    Align::Start | Align::Justify => 0.0,
                    Align::Centre => free / 2.0,
                    Align::End => free,
                };
            // Justified: a wrapped line's free room shared among the spaces between its first
            // and last word (not those it starts or ends with); a paragraph's last line stays
            // at the start, and so does a line with right-to-left words (its trailing space
            // stands first, in visual order).
            let spaces: Vec<bool> = line
                .runs()
                .flat_map(|r| r.visual_clusters().map(|c| c.is_space_or_nbsp()).collect::<Vec<_>>())
                .collect();
            let first_word = spaces.iter().position(|s| !s).unwrap_or(0);
            let last_word = spaces.iter().rposition(|s| !s).unwrap_or(0);
            let inner = spaces.get(first_word..last_word).map_or(0, |s| s.iter().filter(|s| **s).count());
            let ltr = line.runs().all(|r| !r.is_rtl());
            let extra = if align == Align::Justify && ltr && line.break_reason() == BreakReason::Regular && inner > 0 {
                free / inner as f32
            } else {
                0.0
            };
            let mut at_cluster = 0usize;
            let y = top + metrics.baseline;
            for run in line.runs() {
                let font = run.font().clone();
                let size = run.font_size();
                let start = x;
                let mut glyphs = Vec::<KrillaGlyph>::new();
                for cluster in run.visual_clusters() {
                    let i = at_cluster;
                    at_cluster += 1;
                    if cluster.is_ligature_continuation() {
                        if let Some(last) = glyphs.last_mut() {
                            last.text_range.end = cluster.text_range().end;
                        }
                        continue;
                    }
                    let between = i > first_word && i < last_word;
                    let widen = if extra > 0.0 && between && cluster.is_space_or_nbsp() { extra } else { 0.0 };
                    let n = cluster.glyphs().count();
                    if n == 0 && widen > 0.0 {
                        // A space with no glyph of its own: the glyph before it takes the room.
                        if let Some(last) = glyphs.last_mut() {
                            last.x_advance += widen / size;
                        }
                        x += widen;
                    }
                    for (k, glyph) in cluster.glyphs().enumerate() {
                        let advance = glyph.advance + if k + 1 == n { widen } else { 0.0 };
                        glyphs.push(KrillaGlyph::new(
                            GlyphId::new(glyph.id),
                            advance / size,
                            glyph.x / size,
                            glyph.y / size,
                            0.0,
                            cluster.text_range(),
                            None,
                        ));
                        x += advance;
                    }
                }
                let synthesis = run.synthesis();
                // A variable font (one file for every weight) set at the weight asked for.
                let axes: Vec<([u8; 4], f32)> =
                    synthesis.variation_settings().map(|(t, v)| (t.to_bytes(), v)).collect();
                let (data, id) = font.data.into_raw_parts();
                let key = (id, font.index, axes.iter().map(|(t, v)| (*t, v.to_bits())).collect());
                let known = self
                    .used
                    .entry(key)
                    .or_insert_with(|| {
                        if axes.is_empty() {
                            Font::new(data.into(), font.index)
                        } else {
                            let coords: Vec<(Tag, f32)> = axes.iter().map(|(t, v)| (Tag::new(t), *v)).collect();
                            Font::new_variable(data.into(), font.index, &coords)
                        }
                    })
                    .clone();
                // A font krilla cannot read is left out, and its letters with it.
                if let Some(known) = known {
                    // A family with no bold or italic face of its own: drawn heavier (outlined in
                    // its colour) or slanted, as the book window's browser does.
                    if synthesis.embolden() {
                        surface.set_stroke(Some(Stroke {
                            paint: krilla::color::rgb::Color::new(r, g, b).into(),
                            width: size / 30.0,
                            line_join: LineJoin::Round,
                            ..Stroke::default()
                        }));
                    }
                    let slant = synthesis.skew().map(|deg| deg.to_radians().tan());
                    if let Some(t) = slant {
                        // Glyphs lean right about their baseline.
                        surface.push_transform(&Transform::from_row(1.0, 0.0, -t, 1.0, t * y, 0.0));
                    }
                    surface.draw_glyphs(Point::from_xy(start, y), &glyphs, known, text, size, false);
                    if slant.is_some() {
                        surface.pop();
                    }
                    if synthesis.embolden() {
                        surface.set_stroke(None);
                    }
                }
            }
        }
    }
}

/// What kind of face a font family is: what the font list groups it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FontKind {
    Serif,
    Sans,
    Script,
    Display,
    Mono,
    /// Symbols and pictures, or a font that says nothing of its kind.
    Other,
}

/// A font family of this machine, as the *Text styles* window and the text bar offer it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Family {
    pub name: String,
    pub kind: FontKind,
    /// The weights it has faces for (a variable font: from its lightest to its heaviest in
    /// hundreds), lightest first.
    pub weights: Vec<u16>,
    /// Whether it has an italic face of its own.
    pub italic: bool,
}

/// The font families this machine has, sorted, as a text style can name them. Vertical
/// (`@`) and hidden (`.`) variants are left out.
pub fn families() -> Vec<Family> {
    let mut fonts = FontContext::new();
    let mut names: Vec<String> = fonts
        .collection
        .family_names()
        .filter(|n| !n.is_empty() && !n.starts_with(['@', '.']))
        .map(str::to_owned)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
        .into_iter()
        .filter_map(|name| {
            let family = fonts.collection.family_by_name(&name)?;
            let faces = family.fonts();
            let first = faces.first()?;
            let kind = first.load(None).map_or(FontKind::Other, |blob| kind_of(&name, blob.as_ref(), first.index()));
            let hundred = |w: f32| ((w / 100.0).round().clamp(1.0, 9.0) as u16) * 100;
            // A variable face has every weight its weight axis spans.
            let mut weights: Vec<u16> = faces
                .iter()
                .flat_map(|f| match f.axes().iter().find(|a| a.tag.to_be_bytes() == *b"wght") {
                    Some(a) => (hundred(a.min)..=hundred(a.max)).step_by(100).collect(),
                    None => vec![hundred(f.weight().value())],
                })
                .collect();
            weights.sort_unstable();
            weights.dedup();
            let italic = faces.iter().any(|f| f.style() != parley::fontique::FontStyle::Normal);
            Some(Family { name, kind, weights, italic })
        })
        .collect()
}

/// Fonts every reader's computer or phone has: a zine need not carry them.
const EVERYWHERE: [&str; 8] =
    ["Georgia", "Times New Roman", "Arial", "Verdana", "Trebuchet MS", "Courier New", "Helvetica", "Times"];

/// The largest font file a zine carries (bytes): a font for Chinese or Japanese is many
/// times this, and readers of those mostly have one.
const ZINE_FONT_MAX: usize = 4_000_000;

/// The font files the online zine of `doc` carries: a face for each font, weight and slant
/// its texts are set in, when this machine has it and its maker lets it be carried (the
/// OS/2 table's fsType); what cannot be carried is said.
pub fn zine_fonts(doc: &ExportDoc) -> (Vec<c1export::FontFile>, Vec<c1export::Problem>) {
    let mut wanted: Vec<(String, u16, bool)> = Vec::new();
    let styles = &doc.styles;
    let mut want = |s: &TextStyle| {
        if let Some(family) = s.families.first() {
            let key = (family.clone(), s.weight, s.italic);
            if !wanted.contains(&key) {
                wanted.push(key);
            }
        }
    };
    for role in [TextRole::Title, TextRole::Text, TextRole::Caption, TextRole::Added, TextRole::Folio] {
        want(styles.of(role));
    }
    for item in doc.pages.iter().flat_map(|p| &p.items) {
        if let Item::Text { style: Some(own), .. } = item {
            want(own);
        }
    }
    let mut fonts = FontContext::new();
    let mut out: Vec<c1export::FontFile> = Vec::new();
    let mut problems = Vec::new();
    let mut said: Vec<String> = Vec::new();
    let mut say = |name: &str, why: String, problems: &mut Vec<c1export::Problem>| {
        if !said.iter().any(|n| n == name) {
            said.push(name.to_owned());
            problems.push(c1export::Problem::warning(None, why));
        }
    };
    for (name, weight, italic) in wanted {
        if EVERYWHERE.iter().any(|e| e.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let Some(family) = fonts.collection.family_by_name(&name) else { continue };
        let wght = |f: &parley::fontique::FontInfo| -> (u16, u16) {
            let w = |v: f32| v.round().clamp(1.0, 1000.0) as u16;
            match f.axes().iter().find(|a| a.tag.to_be_bytes() == *b"wght") {
                Some(a) => (w(a.min), w(a.max)),
                None => (w(f.weight().value()), w(f.weight().value())),
            }
        };
        let slanted = |f: &parley::fontique::FontInfo| f.style() != parley::fontique::FontStyle::Normal;
        let faces = family.fonts();
        let distance = |f: &parley::fontique::FontInfo| {
            let (lo, hi) = wght(f);
            let off = if weight < lo { lo - weight } else { weight.saturating_sub(hi) };
            // A condensed or wide face only when the family has no other (the zine names no width).
            let narrow = (f.width().ratio() - 1.0).abs() > 0.01;
            (u32::from(narrow) * 100_000) + (u32::from(slanted(f) != italic) * 10_000) + u32::from(off)
        };
        let Some(face) = faces.iter().min_by_key(|f| distance(f)) else { continue };
        let (span, slant) = (wght(face), slanted(face));
        if out.iter().any(|f| f.family == name && f.weight == span && f.italic == slant) {
            continue;
        }
        let Some(blob) = face.load(None) else { continue };
        let data: &[u8] = blob.as_ref();
        if face.index() != 0 || data.starts_with(b"ttcf") {
            say(
                &name,
                format!(
                    "The zine cannot carry the font “{name}” (it comes in a collection of fonts): readers without it see another"
                ),
                &mut problems,
            );
            continue;
        }
        if !embeddable(data) {
            say(
                &name,
                format!(
                    "The zine cannot carry the font “{name}”: its maker does not allow it. Readers without it see another"
                ),
                &mut problems,
            );
            continue;
        }
        if data.len() > ZINE_FONT_MAX {
            let mb = data.len() as f64 / 1e6;
            say(
                &name,
                format!(
                    "The font “{name}” is too large to carry with the zine ({mb:.0} MB): readers without it see another"
                ),
                &mut problems,
            );
            continue;
        }
        out.push(c1export::FontFile { family: name, weight: span, italic: slant, data: data.to_vec() });
    }
    (out, problems)
}

/// Whether a font's maker lets it be carried along with a document: its OS/2 fsType is not
/// "restricted" and not "bitmaps only". A font without an OS/2 table says nothing: yes.
pub fn embeddable(data: &[u8]) -> bool {
    use skrifa::raw::{FileRef, TableProvider};
    let fs = FileRef::new(data)
        .ok()
        .and_then(|f| f.fonts().next())
        .and_then(|f| f.ok())
        .and_then(|f| f.os2().ok())
        .map(|t| t.fs_type());
    fs.is_none_or(|fs| fs & 0x000F != 0x0002 && fs & 0x0200 == 0)
}

/// The kind of the face in `data` (font `index` of a collection), from its OS/2 table: its
/// PANOSE numbers, then its IBM family class; a name that says monospace when neither does.
fn kind_of(name: &str, data: &[u8], index: u32) -> FontKind {
    use skrifa::raw::{FileRef, TableProvider};
    let os2 = FileRef::new(data)
        .ok()
        .and_then(|f| f.fonts().nth(index as usize))
        .and_then(|f| f.ok())
        .and_then(|f| f.os2().ok());
    let (panose, class) = os2.map_or(([0u8; 10], 0), |t| {
        let mut p = [0u8; 10];
        let raw = t.panose_10();
        p[..raw.len().min(10)].copy_from_slice(&raw[..raw.len().min(10)]);
        (p, (t.s_family_class() >> 8) as u8)
    });
    kind_from(name, panose, class)
}

/// [`kind_of`] from the numbers read.
fn kind_from(name: &str, panose: [u8; 10], class: u8) -> FontKind {
    let lower = name.to_lowercase();
    let mono_name = ["mono", "courier", "consol", "code"].iter().any(|w| lower.contains(w));
    match (panose[0], class) {
        (2, _) if panose[3] == 9 => FontKind::Mono,
        _ if mono_name => FontKind::Mono,
        (3, _) | (_, 10) => FontKind::Script,
        (4, _) | (_, 9) => FontKind::Display,
        (5, _) | (_, 12) => FontKind::Other,
        (_, 8) => FontKind::Sans,
        (_, 1..=7) => FontKind::Serif,
        (2, _) if (11..=15).contains(&panose[1]) => FontKind::Sans,
        (2, _) if (2..=10).contains(&panose[1]) => FontKind::Serif,
        _ => FontKind::Other,
    }
}

/// The smallest size a text set to fit its frame is set in, points: one that does not fit
/// even so runs past its frame, as a fixed size would (and is said).
pub const FIT_MIN_PT: f64 = 4.0;
/// The smallest size a caption set to fit its frame is set in, points: a caption that does
/// not fit even so runs down past its frame, as every caption may.
pub const CAPTION_FIT_MIN_PT: f64 = 6.0;

/// Gives each text of `doc` set to fit its frame the largest size at which it does, growing
/// or shrinking from its style's size: from [`FIT_MIN_PT`] ([`CAPTION_FIT_MIN_PT`] for a
/// caption) up to the frame's height, its
/// lines no wider than the frame and all of them inside it. The size is written into the
/// text's own style, so the PDF and the online zine set it the same.
pub fn fit(doc: &mut ExportDoc) {
    let mut setter = Setter::new();
    let styles = doc.styles.clone();
    for page in &mut doc.pages {
        for item in &mut page.items {
            let Item::Text { text, role, at, style, .. } = item else { continue };
            let base = styles.of_text(*role, style).clone();
            if !base.fit {
                continue;
            }
            let least = if *role == TextRole::Caption { CAPTION_FIT_MIN_PT } else { FIT_MIN_PT };
            let size_pt = fit_size(&mut setter, &base.cased(text), &base, at, least);
            *style = Some(Box::new(TextStyle { size_pt, fit: false, ..base }));
        }
    }
}

/// The largest size from `least` up at which `text` fits `at`, its words kept whole.
fn fit_size(setter: &mut Setter, text: &str, style: &TextStyle, at: &MmRect, least: f64) -> f64 {
    let mut fits = |pt: f64| {
        let set = setter.set_wrapped(text, &TextStyle { size_pt: pt, ..style.clone() }, at.w, OverflowWrap::Normal);
        f64::from(set.height) / PT_PER_MM <= at.h + 0.01 && f64::from(set.layout.width()) / PT_PER_MM <= at.w + 0.01
    };
    let (mut lo, mut hi) = (least, (at.h * PT_PER_MM).clamp(least, 400.0));
    if !fits(lo) {
        return lo;
    }
    if fits(hi) {
        return hi;
    }
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo * 10.0).floor() / 10.0
}

#[cfg(test)]
mod kinds {
    use super::*;

    #[test]
    fn a_font_is_grouped_by_what_its_numbers_say() {
        // Georgia: PANOSE serif, IBM class transitional.
        assert_eq!(kind_from("Georgia", [2, 4, 5, 2, 5, 4, 5, 2, 3, 3], 2), FontKind::Serif);
        // Segoe UI: sans by PANOSE and class.
        assert_eq!(kind_from("Segoe UI", [2, 11, 5, 2, 4, 2, 4, 2, 2, 3], 8), FontKind::Sans);
        // Consolas: PANOSE monospaced proportion.
        assert_eq!(kind_from("Consolas", [2, 11, 6, 9, 2, 2, 4, 3, 2, 4], 8), FontKind::Mono);
        // A script face and a decorative one.
        assert_eq!(kind_from("Segoe Script", [3, 11, 5, 4, 2, 0, 0, 0, 0, 3], 10), FontKind::Script);
        assert_eq!(kind_from("Showcard Gothic", [4, 2, 9, 4, 2, 1, 2, 2, 6, 4], 0), FontKind::Display);
        // Nothing said: the name decides monospace, else Other.
        assert_eq!(kind_from("Cascadia Mono", [0; 10], 0), FontKind::Mono);
        assert_eq!(kind_from("Webdings", [5, 3, 1, 2, 1, 5, 9, 6, 7, 3], 0), FontKind::Other);
        assert_eq!(kind_from("Unnamed", [0; 10], 0), FontKind::Other);
    }

    #[test]
    fn this_machines_fonts_are_listed_with_their_kind_and_weights() {
        let all = families();
        assert!(!all.is_empty());
        assert!(all.iter().all(|f| !f.weights.is_empty() && f.weights.iter().all(|w| (100..=900).contains(w))));
        assert!(all.iter().any(|f| f.kind == FontKind::Serif), "some serif");
        // Where this machine has them (Windows), well-known faces in their groups.
        let kind = |n: &str| all.iter().find(|f| f.name == n).map(|f| f.kind);
        for (name, want) in [
            ("Georgia", FontKind::Serif),
            ("Segoe UI", FontKind::Sans),
            ("Consolas", FontKind::Mono),
            ("Segoe Script", FontKind::Script),
            ("DejaVu Serif", FontKind::Serif),
            ("DejaVu Sans", FontKind::Sans),
        ] {
            if let Some(got) = kind(name) {
                assert_eq!(got, want, "{name}");
            }
        }
        if let Some(georgia) = all.iter().find(|f| f.name == "Georgia") {
            assert!(georgia.weights.contains(&400) && georgia.weights.contains(&700) && georgia.italic);
        }
        // A variable family (one face, a weight axis) lists the weights it spans.
        if let Some(bahnschrift) = all.iter().find(|f| f.name == "Bahnschrift") {
            assert!(
                bahnschrift.weights.contains(&300) && bahnschrift.weights.contains(&700),
                "{:?}",
                bahnschrift.weights
            );
        }
    }

    #[test]
    fn a_zine_carries_the_faces_its_texts_use_but_not_fonts_every_reader_has() {
        let mut doc = c1export::ExportDoc {
            schema: c1export::SCHEMA,
            title: String::new(),
            binding: c1export::Binding::Left,
            styles: c1export::Styles::of_book(148.0, 210.0),
            pages: Vec::new(),
        };
        // Georgia (the book's serif) everywhere: nothing to carry.
        let (files, problems) = zine_fonts(&doc);
        assert!(files.is_empty() && problems.is_empty(), "{problems:?}");
        // Where this machine has it, a bold title in Segoe UI carries a face that covers bold.
        if families().iter().any(|f| f.name == "Segoe UI") {
            doc.styles.title.families = vec!["Segoe UI".into()];
            doc.styles.title.weight = 700;
            let (files, problems) = zine_fonts(&doc);
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(files.len(), 1);
            let f = &files[0];
            assert!(
                f.family == "Segoe UI" && f.weight.0 <= 700 && 700 <= f.weight.1 && !f.italic,
                "{:?}",
                (&f.family, f.weight)
            );
            assert!(embeddable(&f.data));
        }
    }
}
