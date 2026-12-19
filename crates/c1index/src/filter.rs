//! What to select. Every set field narrows the result (AND), as in the Python selector
//! (`legacy/c1cat-py/c1cat/selector.py`), whose semantics this follows.

use std::collections::HashMap;
use std::ops::Bound;

use anyhow::{Context, bail};
use c1model::ColorLabel;
use serde::{Deserialize, Serialize};
use tantivy::query::{
    AllQuery, BooleanQuery, ExistsQuery, Occur, Query, QueryParser, RangeQuery, RegexQuery, TermQuery, TermSetQuery,
};
use tantivy::schema::{Field, IndexRecordOption};
use tantivy::{Index, Term};

use crate::edits::Origin;
use crate::history::{LogKind, NetWhat};
use crate::schema::{Dim, Fields, NO_PLACE, flag, normalise_folder};

/// A numeric constraint: `>=4`, `<=2.8`, `2-4`, `3`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Range {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub min_exclusive: bool,
    pub max_exclusive: bool,
}

impl Range {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let t = text.trim();
        let num = |s: &str| s.trim().parse::<f64>().with_context(|| format!("cannot parse number in {text:?}"));
        if let Some((lo, hi)) = t.split_once('-').filter(|(lo, _)| !lo.is_empty()) {
            return Ok(Range { min: Some(num(lo)?), max: Some(num(hi)?), ..Range::default() });
        }
        for (op, build) in [
            (">=", (|v| Range { min: Some(v), ..Range::default() }) as fn(f64) -> Range),
            ("<=", |v| Range { max: Some(v), ..Range::default() }),
            (">", |v| Range { min: Some(v), min_exclusive: true, ..Range::default() }),
            ("<", |v| Range { max: Some(v), max_exclusive: true, ..Range::default() }),
            ("=", |v| Range { min: Some(v), max: Some(v), ..Range::default() }),
        ] {
            if let Some(rest) = t.strip_prefix(op) {
                return Ok(build(num(rest)?));
            }
        }
        let v = num(t)?;
        Ok(Range { min: Some(v), max: Some(v), ..Range::default() })
    }

    /// Whether `v` is within the range.
    pub fn holds(&self, v: f64) -> bool {
        let above = match self.min {
            Some(min) if self.min_exclusive => v > min,
            Some(min) => v >= min,
            None => true,
        };
        let below = match self.max {
            Some(max) if self.max_exclusive => v < max,
            Some(max) => v <= max,
            None => true,
        };
        above && below
    }

    fn bounds<T>(&self, convert: impl Fn(f64) -> T) -> (Bound<T>, Bound<T>) {
        let lo = match self.min {
            None => Bound::Unbounded,
            Some(v) if self.min_exclusive => Bound::Excluded(convert(v)),
            Some(v) => Bound::Included(convert(v)),
        };
        let hi = match self.max {
            None => Bound::Unbounded,
            Some(v) if self.max_exclusive => Bound::Excluded(convert(v)),
            Some(v) => Bound::Included(convert(v)),
        };
        (lo, hi)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Presence<T> {
    None,
    Any,
    Values(T),
}

/// Photos by their grade in one album.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlbumGrade {
    pub album: String,
    pub grade: Presence<Range>,
}

/// Photos in the source's own trash ([`c1model::Photo::trashed`]: Capture One's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trashed {
    #[default]
    Exclude,
    Include,
    Only,
}

/// Photos the user hid (see [`crate::marks`]): left out unless asked for, like the trash.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hidden {
    #[default]
    Exclude,
    Include,
    Only,
}

/// Photos the user deleted, in the app's trash (see [`crate::marks`]): left out of every
/// view but the trash's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bin {
    #[default]
    Exclude,
    Include,
    Only,
}

/// Inclusive millisecond bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeRange {
    pub from: Option<i64>,
    pub to: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BBox {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl BBox {
    /// The square the Python `--near LAT,LON,KM` used (not a true radius).
    pub fn around(lat: f64, lon: f64, km: f64) -> Self {
        let dlat = km / 111.0;
        let dlon = km / (111.0 * lat.to_radians().cos().abs()).max(1e-6);
        BBox { min_lat: lat - dlat, max_lat: lat + dlat, min_lon: lon - dlon, max_lon: lon + dlon }
    }
}

/// A pick from the History tab: the photos some part of the change log is about.
/// The library turns it into `rows` before the filter is compiled.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HistoryPick {
    /// Photos that ended up different between two dates (inclusive, in milliseconds;
    /// `to` of `None` is now).
    Changed { from: i64, to: Option<i64>, what: NetWhat },
    /// The photos some entries of the log are about: those with these sequence numbers
    /// (inclusive), of this kind and from this origin if given. A batch picked from a list
    /// narrowed by origin or kind has other entries between its first and last.
    Entries { first: u64, last: u64, kind: Option<LogKind>, origin: Option<Origin> },
}

/// Fields left out of a JSON filter take their defaults, so callers send only what they set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Source-side ids (`PhotoId::ext`), e.g. Capture One variant keys.
    pub ids: Vec<String>,
    pub assets: Vec<String>,
    pub sources: Vec<String>,
    /// Shell glob over the lower-cased filename, `dscf*.raf`.
    pub filename: Option<String>,
    pub ext: Vec<String>,
    pub ext_not: Vec<String>,
    /// Folder subtree, either slash form.
    pub folder: Option<String>,
    pub rating: Option<Presence<Range>>,
    /// The grade photos have in one album (C1 Studio's own, see [`crate::grades`]): `None`
    /// for those not graded there, which includes photos not in it.
    pub album_grade: Option<AlbumGrade>,
    pub color: Option<Presence<Vec<ColorLabel>>>,
    /// All of these exact keyword paths (`a|b`).
    pub keywords: Vec<String>,
    /// At least one of these.
    pub keywords_any: Vec<String>,
    /// Each of these, or anything beneath it.
    pub keywords_under: Vec<String>,
    pub keywords_not: Vec<String>,
    /// None of these, nor anything beneath them.
    pub keywords_under_not: Vec<String>,
    /// For each of these, some keyword with a name containing it at any level of its
    /// path, ignoring case (Capture One's "keywords contains").
    pub keywords_containing: Vec<String>,
    pub unkeyworded: bool,
    /// Substring of the camera model, case-insensitive.
    pub camera: Option<String>,
    pub lens: Option<String>,
    /// Substring of the camera's maker, case-insensitive.
    pub make: Option<String>,
    pub iso: Option<Range>,
    pub aperture: Option<Range>,
    pub focal: Option<Range>,
    /// Exposure time in seconds.
    pub shutter: Option<Range>,
    /// The original's size in bytes.
    pub file_size: Option<Range>,
    /// The picture as shown (turned and cropped).
    pub megapixels: Option<Range>,
    pub width: Option<Range>,
    pub height: Option<Range>,
    /// `landscape`, `portrait`, `square`, `panorama` as shown: any of these / none of these.
    pub orientation: Vec<String>,
    pub orientation_not: Vec<String>,
    pub captured: Option<TimeRange>,
    /// The span of a trip (see [`crate::trips`]): set apart from `captured`, so a trip and
    /// a range of days picked inside it narrow together.
    pub trip: Option<TimeRange>,
    pub year: Option<i32>,
    /// `YYYY-MM`.
    pub month: Option<String>,
    /// `YYYY-MM-Www`: the days of an ISO week inside a month.
    pub week: Option<String>,
    pub imported: Option<TimeRange>,
    /// Collection ids the photo must be in (each).
    pub collections: Vec<String>,
    pub not_in_collections: Vec<String>,
    /// In at least one of these.
    pub collections_any: Vec<String>,
    /// In no collection at all (`true`), or in at least one (`false`).
    pub uncollected: Option<bool>,
    /// Exact camera models, any of them / none of them.
    pub cameras: Vec<String>,
    pub cameras_not: Vec<String>,
    pub lenses: Vec<String>,
    pub lenses_not: Vec<String>,
    pub makes: Vec<String>,
    pub makes_not: Vec<String>,
    /// None of these colour labels.
    pub colors_not: Vec<ColorLabel>,
    pub gps: Option<bool>,
    /// Photos without a position of their own (none, or one given from their place's
    /// name: [`flag::COARSE_GPS`]), or only those with one.
    pub approx: Option<bool>,
    pub within: Option<BBox>,
    /// Any of these places, each with everything in it: `Poland|Malopolska`, levels as
    /// [`Dim::PlaceTree`] writes them. A city with a last level of [`NO_PLACE`]
    /// (`Japan|Kanto|Tokyo|—`) is the city's photos with no location.
    pub places_under: Vec<String>,
    /// None of these places (each as in `places_under`).
    pub places_under_not: Vec<String>,
    /// Photos with a place (any of country, state, city, location), or without one.
    pub placed: Option<bool>,
    /// Photos with a location (the place's finest level), or without one.
    pub located: Option<bool>,
    /// Only photos with a country but no ISO country code.
    pub no_country_code: bool,
    /// Substring, case-insensitive.
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    /// Free text: words AND-ed, `"a phrase"`, `a OR b`.
    pub text: Option<String>,
    pub edited: Option<bool>,
    /// Only photos whose original cannot be reached now, or only those that can.
    pub offline: Option<bool>,
    pub style: Option<String>,
    pub has_local_layers: bool,
    pub trashed: Trashed,
    pub hidden: Hidden,
    pub bin: Bin,
    pub variant_index: Option<u32>,
    /// From the analysis, each any of its values: `landscape`, `portrait`, ...
    pub shape: Vec<String>,
    /// Main colours: `blue`, `black & white`, ...
    pub hues: Vec<String>,
    /// `dark`, `medium`, `bright`, `clipped highlights`, `blocked shadows`, `low contrast`.
    pub light: Vec<String>,
    /// `sharp`, `soft`, `blurry`.
    pub focus: Vec<String>,
    /// One duplicate group or series: `dup:<row>`, `series:<row>`.
    pub group: Option<String>,
    /// Only photos that look like another image.
    pub duplicates: bool,
    /// Only photos in a burst.
    pub series: bool,
    /// Measured by the analysis, or not yet.
    pub analysed: Option<bool>,
    /// One photo per duplicate group or series (its sharpest): the others are left out.
    /// Not while one group is picked: its photos all show.
    pub stacked: bool,
    /// Made by the library from `stacked` when other filters narrow the photos: the frames
    /// stacked away in these groups (those whose sharpest frame is among the matches) are
    /// left out. A frame whose sharpest does not match stays, so no burst vanishes.
    pub stacked_in: Option<Vec<String>>,
    /// One photo per image: of the image's variants that match, the lowest-numbered. Not
    /// while `variants_of` is set. The library makes `rows_not` of it.
    pub collapse_variants: bool,
    /// Every variant of this photo's image (a row), whatever `collapse_variants` and
    /// `stacked` say. The library makes `rows` of it.
    pub variants_of: Option<u64>,
    /// Detail in the sharpest part of the picture (see `c1analysis::Analysis::sharpness`).
    pub sharpness: Option<Range>,
    /// The photos a part of the change log is about. The only one the UI sends: the
    /// library makes `rows` of it.
    pub history: Option<HistoryPick>,
    /// Only these rows, and none of these (a pick made into rows).
    pub rows: Option<Vec<u64>>,
    pub rows_not: Vec<u64>,
    /// Each of these too.
    pub all_of: Vec<Filter>,
    /// At least one of these, when any are given.
    pub any_of: Vec<Filter>,
}

/// Values known per dimension, for turning substring filters into exact terms.
pub type Distinct = HashMap<Dim, Vec<String>>;

fn term(field: Field, value: &str) -> Box<dyn Query> {
    Box::new(TermQuery::new(Term::from_field_text(field, value), IndexRecordOption::Basic))
}

fn any_of(field: Field, values: impl IntoIterator<Item = String>) -> Box<dyn Query> {
    Box::new(TermSetQuery::new(values.into_iter().map(|v| Term::from_field_text(field, &v))))
}

/// Photos with a location: the place tree goes down to the last level a photo has, and
/// the fourth, the location, is there exactly when the location is.
fn deepest(f: &Fields) -> anyhow::Result<Box<dyn Query>> {
    Ok(Box::new(RegexQuery::from_pattern(r"[^|]*\|[^|]*\|[^|]*\|.+", f.dim(Dim::PlaceTree))?))
}

/// The city of a place path that stands for the city's photos with no location
/// (`Japan|Kanto|Tokyo|—` → `Japan|Kanto|Tokyo`). The index never holds such a path:
/// a place's tree stops at its last level that has a value.
fn no_location_city(path: &str) -> Option<&str> {
    let (city, last) = path.rsplit_once('|')?;
    (last == NO_PLACE && city.matches('|').count() == 2).then_some(city)
}

/// The photos at or under any of `places` (paths of `places_under`): one set of terms for
/// the places, and one location test for all the cities' "(no location)".
fn places_query(f: &Fields, places: &[&String]) -> anyhow::Result<Option<Box<dyn Query>>> {
    let field = f.dim(Dim::PlaceTree);
    let (mut cities, mut plain) = (Vec::new(), Vec::new());
    for p in places {
        match no_location_city(p) {
            Some(city) => cities.push(city.to_owned()),
            None => plain.push((*p).clone()),
        }
    }
    let mut either: Vec<Box<dyn Query>> = Vec::new();
    if !plain.is_empty() {
        either.push(any_of(field, plain));
    }
    if !cities.is_empty() {
        either.push(Box::new(BooleanQuery::new(vec![
            (Occur::Must, any_of(field, cities)),
            (Occur::MustNot, deepest(f)?),
        ])));
    }
    Ok(match either.len() {
        0 => None,
        1 => either.pop(),
        _ => Some(Box::new(BooleanQuery::new(either.into_iter().map(|q| (Occur::Should, q)).collect()))),
    })
}

/// Whether `path` is `place` or somewhere in it.
fn is_under(path: &str, place: &str) -> bool {
    path.strip_prefix(place).is_some_and(|rest| rest.is_empty() || rest.starts_with('|'))
}

/// Picks of one kind (`own`: places in, or out) without those another of them already
/// says: Kraków when Poland is, unless a pick of the `other` kind lies between (Poland,
/// except Małopolskie, but Kraków). Duplicates go too; the order of the rest is kept.
pub fn normalise_places(own: &[String], other: &[String]) -> Vec<String> {
    let between = |p: &str, q: &str| other.iter().any(|o| o != q && o != p && is_under(p, o) && is_under(o, q));
    own.iter()
        .enumerate()
        .filter(|&(i, p)| {
            !own.iter().enumerate().any(|(j, q)| if p == q { j < i } else { is_under(p, q) && !between(p, q) })
        })
        .map(|(_, p)| p.clone())
        .collect()
}

fn row_set(field: Field, rows: &[u64]) -> Box<dyn Query> {
    Box::new(TermSetQuery::new(rows.iter().map(|&row| Term::from_field_u64(field, row))))
}

fn range_u64(field: Field, r: &Range) -> Box<dyn Query> {
    // Integer columns: round the bounds inwards so `>2.5` means `>=3`.
    let (lo, hi) = r.bounds(|v| v);
    let lo = match lo {
        Bound::Included(v) => Bound::Included(Term::from_field_u64(field, v.ceil().max(0.0) as u64)),
        Bound::Excluded(v) => Bound::Included(Term::from_field_u64(field, (v.floor() + 1.0).max(0.0) as u64)),
        Bound::Unbounded => Bound::Unbounded,
    };
    let hi = match hi {
        Bound::Included(v) if v < 0.0 => return Box::new(BooleanQuery::new(vec![])),
        Bound::Included(v) => Bound::Included(Term::from_field_u64(field, v.floor() as u64)),
        Bound::Excluded(v) if v <= 0.0 => return Box::new(BooleanQuery::new(vec![])),
        Bound::Excluded(v) => Bound::Included(Term::from_field_u64(field, (v.ceil() - 1.0) as u64)),
        Bound::Unbounded => Bound::Unbounded,
    };
    Box::new(RangeQuery::new(lo, hi))
}

fn range_f64(field: Field, r: &Range) -> Box<dyn Query> {
    let (lo, hi) = r.bounds(|v| Term::from_field_f64(field, v));
    Box::new(RangeQuery::new(lo, hi))
}

fn range_i64(field: Field, from: Option<i64>, to: Option<i64>) -> Box<dyn Query> {
    let lo = from.map_or(Bound::Unbounded, |v| Bound::Included(Term::from_field_i64(field, v)));
    let hi = to.map_or(Bound::Unbounded, |v| Bound::Included(Term::from_field_i64(field, v)));
    Box::new(RangeQuery::new(lo, hi))
}

/// `dscf*.raf` → an anchored regex over the whole term.
fn glob_to_regex(glob: &str) -> String {
    let mut out = String::new();
    for c in glob.chars() {
        match c {
            '*' => out.push_str(".*"),
            '?' => out.push('.'),
            c if c.is_alphanumeric() || c == '_' => out.push(c),
            c => {
                out.push('\\');
                out.push(c);
            }
        }
    }
    out
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        *self == Filter::default()
    }

    /// Every photo: the trashed, the hidden and those in the bin too.
    pub fn everything() -> Filter {
        Filter { trashed: Trashed::Include, hidden: Hidden::Include, bin: Bin::Include, ..Filter::default() }
    }

    /// This filter with the parts that pick values of `dim` left out: what a sidebar
    /// group counts over, so that picking one value leaves its alternatives visible.
    /// The exclusions of the dimension go too, so an excluded value stays listed to be let go of.
    pub fn without(&self, dim: Dim) -> Filter {
        let mut f = self.clone();
        match dim {
            Dim::Source => f.sources.clear(),
            Dim::Keyword => {
                f.keywords.clear();
                f.keywords_any.clear();
                f.keywords_not.clear();
            }
            Dim::KeywordTree => {
                f.keywords_under.clear();
                f.keywords_under_not.clear();
            }
            Dim::Collection => {
                f.collections.clear();
                f.collections_any.clear();
                f.not_in_collections.clear();
                f.uncollected = None;
                // A grade belongs to an album: other albums are counted without it.
                f.album_grade = None;
            }
            Dim::Camera => {
                f.camera = None;
                f.cameras.clear();
                f.cameras_not.clear();
            }
            Dim::Lens => {
                f.lens = None;
                f.lenses.clear();
                f.lenses_not.clear();
            }
            Dim::Country => f.country = None,
            Dim::State => f.state = None,
            Dim::City => f.city = None,
            // Years, months and weeks are one tree, and a range of days the other way to
            // the same thing: each level counts as if no date were picked, so the whole
            // tree stays visible.
            Dim::Year | Dim::Month | Dim::Week => {
                f.year = None;
                f.month = None;
                f.week = None;
                f.captured = None;
            }
            Dim::Rating => f.rating = None,
            Dim::Color => {
                f.color = None;
                f.colors_not.clear();
            }
            Dim::Ext => {
                f.ext.clear();
                f.ext_not.clear();
            }
            Dim::Make => {
                f.make = None;
                f.makes.clear();
                f.makes_not.clear();
            }
            Dim::Orientation => {
                f.orientation.clear();
                f.orientation_not.clear();
            }
            Dim::Style => f.style = None,
            Dim::Folder => f.folder = None,
            Dim::PlaceTree => {
                f.places_under.clear();
                f.places_under_not.clear();
            }
            Dim::Shape => f.shape.clear(),
            Dim::Hue => f.hues.clear(),
            Dim::Light => f.light.clear(),
            Dim::Focus => f.focus.clear(),
            Dim::Group => f.group = None,
            Dim::Flag => {}
        }
        // Alternatives (the UI's "match any"): a group that picks among this dimension's
        // values is left out whole, as one alternative less would hide the values that
        // picking another would add.
        f.all_of = f.all_of.iter().map(|s| s.without(dim)).collect();
        if f.any_of.iter().any(|s| s.without(dim) != *s) {
            f.any_of.clear();
        }
        f
    }

    /// The place picks. A photo has one place, so places in are alternatives; the deepest
    /// pick over a photo's place decides whether it is in: Poland except Kraków, or not
    /// Poland but Kraków. A place both in and out is out. With no place in, every photo
    /// is, but those of the places out.
    fn place_clauses(
        &self,
        f: &Fields,
        must: &mut Vec<Box<dyn Query>>,
        must_not: &mut Vec<Box<dyn Query>>,
    ) -> anyhow::Result<()> {
        let out = normalise_places(&self.places_under_not, &self.places_under);
        let picked_in: Vec<String> = self.places_under.iter().filter(|p| !out.contains(p)).cloned().collect();
        let inn = normalise_places(&picked_in, &out);
        if inn.is_empty() {
            must_not.extend(places_query(f, &out.iter().collect::<Vec<_>>())?);
            return Ok(());
        }
        // Each place in, less the places out inside it; those with none in one set.
        let below = |p: &String| out.iter().filter(|o| *o != p && is_under(o, p)).collect::<Vec<_>>();
        let (whole, cut): (Vec<&String>, Vec<&String>) = inn.iter().partition(|p| below(p).is_empty());
        let mut either: Vec<Box<dyn Query>> = places_query(f, &whole)?.into_iter().collect();
        for p in cut {
            let mut part = vec![(Occur::Must, places_query(f, &[p])?.expect("one place"))];
            part.extend(places_query(f, &below(p))?.map(|q| (Occur::MustNot, q)));
            either.push(Box::new(BooleanQuery::new(part)));
        }
        must.push(if either.len() == 1 {
            either.remove(0)
        } else {
            Box::new(BooleanQuery::new(either.into_iter().map(|q| (Occur::Should, q)).collect()))
        });
        Ok(())
    }

    pub fn to_query(&self, index: &Index, f: &Fields, distinct: &Distinct) -> anyhow::Result<Box<dyn Query>> {
        let mut must: Vec<Box<dyn Query>> = Vec::new();
        let mut must_not: Vec<Box<dyn Query>> = Vec::new();
        let flag_field = f.dim(Dim::Flag);
        let has = |name: &str| term(flag_field, name);

        if let Some(rows) = &self.rows {
            must.push(if rows.is_empty() { Box::new(BooleanQuery::new(vec![])) } else { row_set(f.row, rows) });
        }
        if !self.rows_not.is_empty() {
            must_not.push(row_set(f.row, &self.rows_not));
        }
        if !self.ids.is_empty() {
            must.push(any_of(f.ext_id, self.ids.iter().cloned()));
        }
        if !self.assets.is_empty() {
            must.push(any_of(f.asset, self.assets.iter().cloned()));
        }
        if !self.sources.is_empty() {
            must.push(any_of(f.dim(Dim::Source), self.sources.iter().cloned()));
        }
        if let Some(glob) = &self.filename {
            must.push(Box::new(RegexQuery::from_pattern(&glob_to_regex(&glob.to_lowercase()), f.filename)?));
        }
        let ext = |list: &[String]| -> Box<dyn Query> {
            any_of(f.dim(Dim::Ext), list.iter().map(|e| e.trim_start_matches('.').to_lowercase()))
        };
        if !self.ext.is_empty() {
            must.push(ext(&self.ext));
        }
        if !self.ext_not.is_empty() {
            must_not.push(ext(&self.ext_not));
        }
        self.place_clauses(f, &mut must, &mut must_not)?;
        match self.placed {
            // Every place has its top level in the place tree.
            Some(true) => must.push(Box::new(ExistsQuery::new(Dim::PlaceTree.field_name().to_owned(), false))),
            Some(false) => must_not.push(Box::new(ExistsQuery::new(Dim::PlaceTree.field_name().to_owned(), false))),
            None => {}
        }
        if let Some(located) = self.located {
            // The place tree goes down to the last level a photo has: the fourth, the
            // location, is there exactly when the location is.
            if located { must.push(deepest(f)?) } else { must_not.push(deepest(f)?) }
        }
        if self.no_country_code {
            must.push(has(flag::NO_COUNTRY_CODE));
        }
        if let Some(folder) = &self.folder {
            must.push(term(f.folder, &normalise_folder(folder)));
        }

        match &self.rating {
            None => {}
            Some(Presence::None) => must_not.push(has(flag::RATED)),
            Some(Presence::Any) => must.push(has(flag::RATED)),
            Some(Presence::Values(r)) => must.push(range_u64(f.rating, r)),
        }
        if let Some(AlbumGrade { album, grade }) = &self.album_grade {
            let terms = |keep: &dyn Fn(u8) -> bool| {
                any_of(f.album_grade, (1..=5).filter(|&g| keep(g)).map(|g| crate::grades::term(album, g)))
            };
            match grade {
                Presence::None => must_not.push(terms(&|_| true)),
                Presence::Any => must.push(terms(&|_| true)),
                Presence::Values(r) => must.push(terms(&|g| r.holds(f64::from(g)))),
            }
        }
        match &self.color {
            None => {}
            Some(Presence::None) => must_not.push(has(flag::COLORED)),
            Some(Presence::Any) => must.push(has(flag::COLORED)),
            Some(Presence::Values(colors)) => {
                must.push(any_of(f.dim(Dim::Color), colors.iter().map(|c| c.name().to_owned())));
            }
        }

        let kw = f.dim(Dim::Keyword);
        let tree = f.dim(Dim::KeywordTree);
        for path in &self.keywords {
            must.push(term(kw, path));
        }
        if !self.keywords_any.is_empty() {
            must.push(any_of(kw, self.keywords_any.iter().cloned()));
        }
        for path in &self.keywords_under {
            must.push(term(tree, path));
        }
        for path in &self.keywords_not {
            must_not.push(term(kw, path));
        }
        for path in &self.keywords_under_not {
            must_not.push(term(tree, path));
        }
        for needle in &self.keywords_containing {
            let needle = needle.to_lowercase();
            // Every node of the keyword tree is a value, so testing each one's own name
            // covers every level.
            let values: Vec<String> = distinct
                .get(&Dim::KeywordTree)
                .into_iter()
                .flatten()
                .filter(|v| v.rsplit('|').next().is_some_and(|name| name.to_lowercase().contains(&needle)))
                .cloned()
                .collect();
            must.push(any_of(tree, values));
        }
        if self.unkeyworded {
            must_not.push(has(flag::KEYWORDED));
        }

        for (dim, needle) in [
            (Dim::Camera, &self.camera),
            (Dim::Lens, &self.lens),
            (Dim::Make, &self.make),
            (Dim::City, &self.city),
            (Dim::State, &self.state),
            (Dim::Country, &self.country),
            (Dim::Style, &self.style),
        ] {
            if let Some(needle) = needle {
                let lens = dim == Dim::Lens;
                let typed = needle.to_lowercase();
                // `lens:Fujifilm XF23` looks for the index's name, `XF23`.
                let needle = if lens { c1model::lens::lens_pick(needle).to_lowercase() } else { typed.clone() };
                // And `lens:fujinon` finds the Fujifilm lenses whose maker the index left out.
                let with_maker = |v: &str| {
                    lens && c1model::lens::lens_with_maker(v).is_some_and(|long| long.to_lowercase().contains(&typed))
                };
                let values: Vec<String> = distinct
                    .get(&dim)
                    .into_iter()
                    .flatten()
                    .filter(|v| v.to_lowercase().contains(&needle) || with_maker(v))
                    .cloned()
                    .collect();
                // No value contains it: an empty set query matches nothing, as it should.
                must.push(any_of(f.dim(dim), values));
            }
        }

        if let Some(r) = &self.iso {
            must.push(range_u64(f.iso, r));
        }
        if let Some(r) = &self.aperture {
            must.push(range_f64(f.aperture, r));
        }
        for (field, range) in [(f.focal, &self.focal), (f.shutter, &self.shutter), (f.megapixels, &self.megapixels)] {
            if let Some(r) = range {
                must.push(range_f64(field, r));
            }
        }
        for (field, range) in [(f.size, &self.file_size), (f.width, &self.width), (f.height, &self.height)] {
            if let Some(r) = range {
                must.push(range_u64(field, r));
            }
        }
        if let Some(t) = &self.captured {
            must.push(range_i64(f.captured, t.from, t.to));
        }
        if let Some(t) = &self.trip {
            must.push(range_i64(f.captured, t.from, t.to));
        }
        if let Some(year) = self.year {
            must.push(term(f.dim(Dim::Year), &year.to_string()));
        }
        if let Some(month) = &self.month {
            must.push(term(f.dim(Dim::Month), month));
        }
        if let Some(week) = &self.week {
            must.push(term(f.dim(Dim::Week), week));
        }
        if let Some(t) = &self.imported {
            must.push(range_i64(f.imported, t.from, t.to));
        }

        let coll = f.dim(Dim::Collection);
        for id in &self.collections {
            must.push(term(coll, id));
        }
        for id in &self.not_in_collections {
            must_not.push(term(coll, id));
        }
        if !self.collections_any.is_empty() {
            must.push(any_of(coll, self.collections_any.iter().cloned()));
        }
        match self.uncollected {
            Some(true) => must_not.push(Box::new(ExistsQuery::new(Dim::Collection.field_name().to_owned(), false))),
            Some(false) => must.push(Box::new(ExistsQuery::new(Dim::Collection.field_name().to_owned(), false))),
            None => {}
        }
        for (dim, include, exclude) in [
            (Dim::Camera, &self.cameras, &self.cameras_not),
            (Dim::Lens, &self.lenses, &self.lenses_not),
            (Dim::Make, &self.makes, &self.makes_not),
            (Dim::Orientation, &self.orientation, &self.orientation_not),
        ] {
            // A lens picked by the name its file gives finds the index's name for it.
            let named = |v: &String| if dim == Dim::Lens { c1model::lens::lens_pick(v) } else { v.clone() };
            if !include.is_empty() {
                must.push(any_of(f.dim(dim), include.iter().map(named)));
            }
            if !exclude.is_empty() {
                must_not.push(any_of(f.dim(dim), exclude.iter().map(named)));
            }
        }
        if !self.colors_not.is_empty() {
            must_not.push(any_of(f.dim(Dim::Color), self.colors_not.iter().map(|c| c.name().to_owned())));
        }

        match self.gps {
            Some(true) => must.push(has(flag::GPS)),
            Some(false) => must_not.push(has(flag::GPS)),
            None => {}
        }
        // A position of its own: GPS, and not given from the place's name.
        let exact = || -> Box<dyn Query> {
            Box::new(BooleanQuery::new(vec![(Occur::Must, has(flag::GPS)), (Occur::MustNot, has(flag::COARSE_GPS))]))
        };
        match self.approx {
            Some(true) => must_not.push(exact()),
            Some(false) => must.push(exact()),
            None => {}
        }
        if let Some(b) = &self.within {
            let lat = Range { min: Some(b.min_lat), max: Some(b.max_lat), ..Range::default() };
            let lon = Range { min: Some(b.min_lon), max: Some(b.max_lon), ..Range::default() };
            must.push(range_f64(f.lat, &lat));
            must.push(range_f64(f.lon, &lon));
        }

        if let Some(text) = &self.text {
            let mut parser = QueryParser::for_index(index, vec![f.text]);
            parser.set_conjunction_by_default();
            must.push(parser.parse_query(text).with_context(|| format!("cannot parse text query {text:?}"))?);
        }

        match self.edited {
            Some(true) => must.push(has(flag::EDITED)),
            Some(false) => must_not.push(has(flag::EDITED)),
            None => {}
        }
        match self.offline {
            Some(true) => must.push(has(flag::OFFLINE)),
            Some(false) => must_not.push(has(flag::OFFLINE)),
            None => {}
        }
        if self.has_local_layers {
            must.push(has(flag::LOCAL_LAYERS));
        }
        match self.trashed {
            Trashed::Exclude => must_not.push(has(flag::TRASHED)),
            Trashed::Include => {}
            Trashed::Only => must.push(has(flag::TRASHED)),
        }
        match self.hidden {
            Hidden::Exclude => must_not.push(has(flag::HIDDEN)),
            Hidden::Include => {}
            Hidden::Only => must.push(has(flag::HIDDEN)),
        }
        match self.bin {
            Bin::Exclude => must_not.push(has(flag::BINNED)),
            Bin::Include => {}
            Bin::Only => must.push(has(flag::BINNED)),
        }
        for (dim, values) in
            [(Dim::Shape, &self.shape), (Dim::Hue, &self.hues), (Dim::Light, &self.light), (Dim::Focus, &self.focus)]
        {
            if !values.is_empty() {
                must.push(any_of(f.dim(dim), values.iter().cloned()));
            }
        }
        if let Some(g) = &self.group {
            must.push(term(f.dim(Dim::Group), g));
        }
        if self.stacked && self.group.is_none() {
            must_not.push(has(flag::STACKED_AWAY));
        }
        if let (Some(groups), None) = (&self.stacked_in, &self.group) {
            must_not.push(Box::new(BooleanQuery::new(vec![
                (Occur::Must, has(flag::STACKED_AWAY)),
                (Occur::Must, any_of(f.dim(Dim::Group), groups.iter().cloned())),
            ])));
        }
        if self.duplicates {
            must.push(has(flag::DUPLICATE));
        }
        if self.series {
            must.push(has(flag::SERIES));
        }
        if let Some(r) = &self.sharpness {
            must.push(range_f64(f.sharpness, r));
        }
        match self.analysed {
            Some(true) => must.push(has(flag::ANALYSED)),
            Some(false) => must_not.push(has(flag::ANALYSED)),
            None => {}
        }
        if let Some(i) = self.variant_index {
            let i = f64::from(i);
            must.push(range_u64(f.variant_index, &Range { min: Some(i), max: Some(i), ..Range::default() }));
        }

        // Whether hidden, trashed and deleted photos are in is the outer filter's to say: a
        // sub-filter left at its default (Exclude) would otherwise keep them out of a view
        // that shows them, or make `Only` find nothing.
        let inner = |sub: &Filter| Filter {
            trashed: Trashed::Include,
            hidden: Hidden::Include,
            bin: Bin::Include,
            ..sub.clone()
        };
        for sub in &self.all_of {
            must.push(inner(sub).to_query(index, f, distinct)?);
        }
        if !self.any_of.is_empty() {
            let mut either = Vec::new();
            for sub in &self.any_of {
                either.push((Occur::Should, inner(sub).to_query(index, f, distinct)?));
            }
            must.push(Box::new(BooleanQuery::new(either)));
        }

        if must.is_empty() {
            must.push(Box::new(AllQuery));
        }
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = must.into_iter().map(|q| (Occur::Must, q)).collect();
        clauses.extend(must_not.into_iter().map(|q| (Occur::MustNot, q)));
        Ok(Box::new(BooleanQuery::new(clauses)))
    }
}

pub fn parse_color(text: &str) -> anyhow::Result<Presence<Vec<ColorLabel>>> {
    match text.trim().to_lowercase().as_str() {
        "none" => Ok(Presence::None),
        "any" => Ok(Presence::Any),
        list => {
            let mut colors = Vec::new();
            for name in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                match ColorLabel::from_name(name) {
                    Some(c) => colors.push(c),
                    None => {
                        bail!("unknown colour {name:?}; choose from red, orange, yellow, green, blue, pink, purple")
                    }
                }
            }
            Ok(Presence::Values(colors))
        }
    }
}

pub fn parse_rating(text: &str) -> anyhow::Result<Presence<Range>> {
    match text.trim().to_lowercase().as_str() {
        "none" => Ok(Presence::None),
        "any" => Ok(Presence::Any),
        other => Ok(Presence::Values(Range::parse(other)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_parse_like_the_python_selector() {
        assert_eq!(Range::parse(">=4").unwrap(), Range { min: Some(4.0), ..Range::default() });
        assert_eq!(Range::parse("2-4").unwrap(), Range { min: Some(2.0), max: Some(4.0), ..Range::default() });
        assert_eq!(Range::parse("1.4-2.8").unwrap().max, Some(2.8));
        assert_eq!(Range::parse("3").unwrap(), Range { min: Some(3.0), max: Some(3.0), ..Range::default() });
        assert!(Range::parse("<2.8").unwrap().max_exclusive);
        assert!(Range::parse("abc").is_err());
    }

    #[test]
    fn globs_become_anchored_regexes() {
        assert_eq!(glob_to_regex("dscf*.raf"), "dscf.*\\.raf");
        assert_eq!(glob_to_regex("a?b"), "a.b");
    }

    #[test]
    fn the_date_tree_counts_as_if_no_date_were_picked() {
        let f = Filter {
            year: Some(2024),
            month: Some("2024-05".into()),
            week: Some("2024-05-W20".into()),
            camera: Some("X".into()),
            ..Filter::default()
        };
        for dim in [Dim::Year, Dim::Month, Dim::Week] {
            assert_eq!(f.without(dim), Filter { camera: Some("X".into()), ..Filter::default() });
        }
        let range = Filter { captured: Some(TimeRange { from: Some(0), to: None }), ..Filter::default() };
        assert_eq!(range.without(Dim::Year), Filter::default());
    }

    #[test]
    fn albums_count_without_a_grade_in_one_and_ranges_hold_their_bounds() {
        let grade = AlbumGrade { album: "10".into(), grade: Presence::Any };
        let f = Filter { collections: vec!["10".into()], album_grade: Some(grade.clone()), ..Filter::default() };
        assert_eq!(f.without(Dim::Collection), Filter::default());
        assert_eq!(f.without(Dim::Rating).album_grade, Some(grade));
        let r = Range::parse(">3").unwrap();
        assert!(!r.holds(3.0) && r.holds(4.0));
        assert!(Range::parse("2-4").unwrap().holds(4.0));
    }

    #[test]
    fn the_place_tree_counts_without_its_picks_but_with_no_location() {
        let f = Filter {
            places_under: vec!["Japan|Kanto|Tokyo|—".into()],
            places_under_not: vec!["Japan|Kanto".into()],
            located: Some(false),
            ..Filter::default()
        };
        // "No location" is a row of its own: the tree counts the photos it leaves.
        assert_eq!(f.without(Dim::PlaceTree), Filter { located: Some(false), ..Filter::default() });
    }

    #[test]
    fn places_in_a_picked_place_are_that_place() {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let tidy = |own: &[&str]| normalise_places(&v(own), &[]);
        assert_eq!(tidy(&["Poland|—|Kraków", "Poland"]), v(&["Poland"]));
        assert_eq!(tidy(&["Poland|Małopolskie|Kraków", "Poland|—|Kraków", "Poland"]), v(&["Poland"]));
        assert_eq!(tidy(&["Japan|Kanto|Tokyo|—", "Japan|Kanto|Tokyo"]), v(&["Japan|Kanto|Tokyo"]));
        assert_eq!(tidy(&["Poland", "Germany", "Poland"]), v(&["Poland", "Germany"]));
        // A name that only starts like another is not in it.
        assert_eq!(tidy(&["Poland|—|Kra", "Poland|—|Kraków"]), v(&["Poland|—|Kra", "Poland|—|Kraków"]));
        // A pick of the other kind between keeps both: Poland, except Małopolskie, but Kraków.
        let between = normalise_places(&v(&["Poland", "Poland|Małopolskie|Kraków"]), &v(&["Poland|Małopolskie"]));
        assert_eq!(between, v(&["Poland", "Poland|Małopolskie|Kraków"]));
    }

    #[test]
    fn a_city_without_location_is_four_levels_ending_in_none() {
        assert_eq!(no_location_city("Japan|Kanto|Tokyo|—"), Some("Japan|Kanto|Tokyo"));
        assert_eq!(no_location_city("Japan|—"), None);
        assert_eq!(no_location_city("Japan|Kanto|Tokyo"), None);
    }

    #[test]
    fn time_ranges_take_either_bound() {
        let f: Filter = serde_json::from_str(r#"{"captured":{"from":1000}}"#).unwrap();
        assert_eq!(f.captured, Some(TimeRange { from: Some(1000), to: None }));
    }

    #[test]
    fn colours_parse() {
        assert_eq!(parse_color("red, blue").unwrap(), Presence::Values(vec![ColorLabel::Red, ColorLabel::Blue]));
        assert!(parse_color("teal").is_err());
    }
}
