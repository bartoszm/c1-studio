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
use krilla::geom::Point;
use krilla::num::NormalizedF32;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{Font, GlyphId, KrillaGlyph};
use parley::style::{FontFamily, FontFamilyName, GenericFamily, LineHeight, OverflowWrap, StyleProperty};
use parley::{BreakReason, FontContext, Layout, LayoutContext};

/// What lays texts out: the machine's fonts, read once, and those already given to the file.
pub struct Setter {
    fonts: FontContext,
    layouts: LayoutContext<()>,
    used: HashMap<(u64, u32), Option<Font>>,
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
                let (data, id) = font.data.into_raw_parts();
                let known =
                    self.used.entry((id, font.index)).or_insert_with(|| Font::new(data.into(), font.index)).clone();
                // A font krilla cannot read is left out, and its letters with it.
                if let Some(known) = known {
                    surface.draw_glyphs(Point::from_xy(start, y), &glyphs, known, text, size, false);
                }
            }
        }
    }
}

/// The font families this machine has, sorted, as a text style can name them: what the
/// *Text styles* window offers. Vertical (`@`) and hidden (`.`) variants are left out.
pub fn families() -> Vec<String> {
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
            let size_pt = fit_size(&mut setter, text, &base, at, least);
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
