//! Places and positions: GPX tracks, the map, place names and their levels, filling
//! places from neighbours, country codes.

use super::*;
use crate::edits::clean_text;

/// The system dialog for a GPX track; None if cancelled.
#[tauri::command]
pub(crate) async fn pick_gpx(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app.dialog().file().set_title("GPX track").add_filter("GPX track", &["gpx"]).blocking_pick_file();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

#[derive(Deserialize)]
pub(crate) struct GpxSettings {
    path: String,
    /// The camera clock's distance east of UTC, in minutes: Capture One keeps the time on
    /// the camera's clock.
    offset_minutes: i64,
    /// Fixes further apart than this are a break in the recording.
    max_gap_minutes: i64,
    /// Also move photos that already have a position.
    overwrite: bool,
}

#[derive(Serialize)]
pub(crate) struct GpxPlan {
    fixes: usize,
    /// The track's first and last fix, UTC milliseconds.
    from: i64,
    to: i64,
    /// Photos in view taken during the track.
    candidates: usize,
    /// Of them, the ones the track places.
    matched: usize,
    /// A few of them, to show: row, latitude, longitude.
    sample: Vec<(u64, f64, f64)>,
}

/// How many photos were considered, the track, and the photos it places with where.
pub(crate) type GpxMatches = (usize, Vec<c1index::gpx::Fix>, Vec<(u64, Photo, (f64, f64))>);

/// The photos `filter` selects that the track places: row, the photo's position then (for
/// undo), and the new one.
pub(crate) fn gpx_matches(s: &Session, filter: &Filter, set: &GpxSettings) -> Result<GpxMatches, String> {
    let file = std::fs::read_to_string(&set.path).map_err(|e| format!("{}: {e}", set.path))?;
    let fixes = c1index::gpx::parse(&file).map_err(text_of)?;
    let offset = set.offset_minutes * 60_000;
    let (first, last) = (fixes[0].at + offset, fixes[fixes.len() - 1].at + offset);
    let window = c1index::TimeRange {
        from: Some(filter.captured.and_then(|c| c.from).map_or(first, |f| f.max(first))),
        to: Some(filter.captured.and_then(|c| c.to).map_or(last, |t| t.min(last))),
    };
    let narrowed = Filter {
        captured: Some(window),
        gps: if set.overwrite { filter.gps } else { Some(false) },
        within: if set.overwrite { filter.within } else { None },
        ..filter.clone()
    };
    let rows = s.library.query(&narrowed, &QueryOptions::default()).map_err(text)?.rows;
    let mut found = Vec::new();
    for row in &rows {
        let Some(photo) = s.library.photo(*row).map_err(text)? else { continue };
        let Some(taken) = photo.captured_at else { continue };
        if let Some(at) = c1index::gpx::locate(&fixes, taken - offset, set.max_gap_minutes * 60_000) {
            found.push((*row, photo, at));
        }
    }
    Ok((rows.len(), fixes, found))
}

/// What importing the track would do to the photos `filter` selects.
#[tauri::command]
pub(crate) async fn gpx_plan(app: State<'_, App>, filter: Filter, settings: GpxSettings) -> Result<GpxPlan, String> {
    let s = app.session()?;
    let (candidates, fixes, found) = gpx_matches(&s, &filter, &settings)?;
    Ok(GpxPlan {
        fixes: fixes.len(),
        from: fixes[0].at,
        to: fixes[fixes.len() - 1].at,
        candidates,
        matched: found.len(),
        sample: found.iter().take(5).map(|(row, _, (lat, lon))| (*row, *lat, *lon)).collect(),
    })
}

/// Gives the photos the track places their positions, as one edit. Returns the ops that undo it.
#[tauri::command]
pub(crate) async fn gpx_apply(
    app: State<'_, App>,
    filter: Filter,
    settings: GpxSettings,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let (_, _, found) = gpx_matches(&s, &filter, &settings)?;
    let changes: Vec<(u64, Op)> = found
        .into_iter()
        .map(|(row, photo, (lat, lon))| {
            let value = GeoPoint { lat, lon, alt: None, origin: GeoOrigin::Gpx };
            (row, Op::SetGeo { base: photo.geo, value: Some(value) })
        })
        .collect();
    s.touched();
    s.library.edit_as(&changes, Origin::Gpx).map_err(text_of)
}

/// The map's markers for the photos `filter` selects, clustered for what the map shows.
#[tauri::command]
pub(crate) async fn map(
    app: State<'_, App>,
    filter: Filter,
    view: c1index::MapView,
) -> Result<c1index::MapResult, String> {
    app.session()?.library.map(&filter, &view).map_err(text_of)
}

/// Where photos are (their own positions, or their places'), for the map to show them all.
#[tauri::command]
pub(crate) async fn area(app: State<'_, App>, rows: Vec<u64>) -> Result<c1index::Area, String> {
    app.session()?.library.area(&rows).map_err(text_of)
}

/// Where a place is by the offline gazetteer, at the finest level it knows it: where the
/// map goes for an AI guess that names a place but gives no position.
#[tauri::command]
pub(crate) async fn place_point(place: Place) -> Option<c1geo::Approx> {
    c1geo::gazetteer().locate(&place)
}

/// The places `filter`'s photos name that the gazetteer does not know at that level and
/// that were not looked up online yet.
#[tauri::command]
pub(crate) async fn unresolved_places(app: State<'_, App>, filter: Filter) -> Result<Vec<c1index::Unresolved>, String> {
    app.session()?.library.unresolved_places(&filter).map_err(text_of)
}

/// What online lookups found for places (or that they found nothing).
#[tauri::command]
pub(crate) async fn set_place_points(app: State<'_, App>, items: Vec<c1index::PlaceLookup>) -> Result<(), String> {
    app.session()?.library.set_place_points(&items).map_err(text_of)
}

/// Gives the photos at each place (of those `filter` selects, with no position) the
/// place's position. Returns the ops that undo it.
#[tauri::command]
pub(crate) async fn promote_places(
    app: State<'_, App>,
    filter: Filter,
    paths: Vec<String>,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.promote(&filter, &paths).map_err(text_of)
}

/// Gives the photos among `rows` with no position their place's position.
#[tauri::command]
pub(crate) async fn promote_rows(app: State<'_, App>, rows: Vec<u64>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.promote_rows(&rows).map_err(text_of)
}

/// For the photos among `rows` with a position, the place fields it would fill.
#[tauri::command]
pub(crate) async fn fill_plan(app: State<'_, App>, rows: Vec<u64>) -> Result<Vec<c1index::FillGroup>, String> {
    app.session()?.library.fill_plan(&rows).map_err(text_of)
}

/// Fills the empty place fields of the photos among `rows` from their positions.
#[tauri::command]
pub(crate) async fn fill_places(app: State<'_, App>, rows: Vec<u64>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.fill_places(&rows).map_err(text_of)
}

/// What placing `filter`'s photos from the photos taken just before and after would do.
#[tauri::command]
pub(crate) async fn neighbour_plan(
    app: State<'_, App>,
    filter: Filter,
    settings: c1index::NeighbourSettings,
) -> Result<c1index::NeighbourPlan, String> {
    app.session()?.library.neighbour_plan(&filter, &settings).map_err(text_of)
}

#[tauri::command]
pub(crate) async fn neighbour_apply(
    app: State<'_, App>,
    filter: Filter,
    settings: c1index::NeighbourSettings,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.neighbour_apply(&filter, &settings).map_err(text_of)
}

/// A place path's levels, `Poland|—|Kraków` → country, no state, city: a level the
/// index writes as `—` is no value.
pub(crate) fn place_levels(path: &str) -> Vec<Option<String>> {
    path.split('|').map(|l| Some(l.trim().to_owned()).filter(|l| !l.is_empty() && l != c1index::NO_PLACE)).collect()
}

/// `place` moved to `to`: its first `to.len()` levels (country, state, city, location)
/// become `to`'s; the levels below stay. `code` sets the ISO country code too.
pub(crate) fn moved_place(place: &Place, to: &[Option<String>], code: Option<&str>) -> Place {
    let mut out = place.clone();
    let levels = [&mut out.country, &mut out.state, &mut out.city, &mut out.location];
    for (level, value) in levels.into_iter().zip(to) {
        *level = value.clone();
    }
    if let Some(code) = code {
        out.country_code = clean_text("country_code", code);
    }
    out
}

/// Renames or joins a place: every photo at or under `from` moves to `to`, a path of the
/// same depth (an existing place joins them, a new one renames), as one edit. `code`,
/// when given, is the ISO code to set with a new country. Returns the ops that undo it.
#[tauri::command]
pub(crate) async fn move_place(
    app: State<'_, App>,
    from: String,
    to: String,
    code: Option<String>,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let target = place_levels(&to);
    if target.len() != from.split('|').count() || target.len() > 4 {
        return Err(format!("{to:?} is not at the level of {from:?}"));
    }
    if target.last().is_none_or(|l| l.is_none()) {
        return Err("the new name cannot be empty".into());
    }
    let filter = Filter { places_under: vec![from], ..Filter::everything() };
    let options = QueryOptions { sort: c1index::Sort::Row, ..QueryOptions::default() };
    let rows = s.library.query(&filter, &options).map_err(text_of)?.rows;
    s.touched();
    s.library
        .edit_photos(&rows, |_, photo| {
            let value = moved_place(&photo.place, &target, code.as_deref());
            Ok(vec![Op::SetPlace { base: photo.place.clone(), value }])
        })
        .map_err(text_of)
}

/// Photos in view with a country but no ISO country code, by country.
#[tauri::command]
pub(crate) async fn missing_country_codes(
    app: State<'_, App>,
    filter: Filter,
) -> Result<Vec<(String, Vec<u64>)>, String> {
    let s = app.session()?;
    let filter = Filter { no_country_code: true, ..filter };
    let options = QueryOptions { sort: c1index::Sort::Row, ..QueryOptions::default() };
    let rows = s.library.query(&filter, &options).map_err(text_of)?.rows;
    let mut by_country: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for row in rows {
        if let Some(country) = s.library.photo(row).map_err(text)?.and_then(|p| p.place.country) {
            by_country.entry(country).or_default().push(row);
        }
    }
    Ok(by_country.into_iter().collect())
}

/// Sets the ISO country code on photos, as one edit (one undo). Each item: the photos
/// and their code.
#[tauri::command]
pub(crate) async fn set_country_codes(
    app: State<'_, App>,
    items: Vec<(Vec<u64>, String)>,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let mut codes = BTreeMap::new();
    for (rows, code) in items {
        let code = clean_text("country_code", &code).ok_or("an empty country code")?;
        codes.extend(rows.into_iter().map(|row| (row, code.clone())));
    }
    let rows: Vec<u64> = codes.keys().copied().collect();
    s.touched();
    s.library
        .edit_photos(&rows, |row, photo| {
            let Some(code) = codes.get(&row) else { return Ok(vec![]) };
            let value = Place { country_code: Some(code.clone()), ..photo.place.clone() };
            Ok(vec![Op::SetPlace { base: photo.place.clone(), value }])
        })
        .map_err(text_of)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_place_takes_the_new_levels_and_keeps_the_ones_below() {
        let krakow = Place {
            country: Some("Poland".into()),
            city: Some("Krakow".into()),
            location: Some("Rynek".into()),
            country_code: Some("PL".into()),
            ..Place::default()
        };
        // Poland|—|Krakow joins Poland|Malopolska|Kraków: the state is set, Rynek stays.
        let moved = moved_place(&krakow, &place_levels("Poland|Malopolska|Kraków"), None);
        assert_eq!(moved.state.as_deref(), Some("Malopolska"));
        assert_eq!(moved.city.as_deref(), Some("Kraków"));
        assert_eq!(moved.location.as_deref(), Some("Rynek"));
        assert_eq!(moved.country_code.as_deref(), Some("PL"));
        // A country renamed with its code.
        let usa = Place { country: Some("USA".into()), city: Some("New York".into()), ..Place::default() };
        let renamed = moved_place(&usa, &place_levels("United States"), Some("us"));
        assert_eq!((renamed.country.as_deref(), renamed.country_code.as_deref()), (Some("United States"), Some("US")));
        assert_eq!(renamed.city.as_deref(), Some("New York"));
        // Into a place with no state: the state goes.
        let into = moved_place(&moved, &place_levels("Poland|—|Kraków"), None);
        assert_eq!(into.state, None);
    }
}
