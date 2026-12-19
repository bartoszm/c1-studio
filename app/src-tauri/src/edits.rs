//! Edits to photos and albums: fields, copy and paste, keywords and their remaps,
//! collection changes. They are queued in the library until written.

use super::*;

/// An edit from the UI, applied to every photo it names.
#[derive(Deserialize)]
pub(crate) enum Edit {
    Rating(Option<u8>),
    Color(Option<ColorLabel>),
    /// Keyword paths, levels joined by `|`.
    AddKeywords(Vec<String>),
    RemoveKeywords(Vec<String>),
    /// Location fields by name (`city`, `state`, `country`, `country_code`, `location`);
    /// empty clears one. Fields not named keep each photo's own value.
    Place(BTreeMap<String, String>),
    /// IPTC text fields by name (`description`, `headline`, `title`, `creator`,
    /// `copyright`, `job_id`, `instructions`, `source`); empty clears one.
    Iptc(BTreeMap<String, String>),
    /// Latitude and longitude in degrees; `None` clears.
    Geo(Option<[f64; 2]>),
    /// Into an album, or out of it, by collection id.
    AddToAlbum(String),
    RemoveFromAlbum(String),
}

pub(crate) fn place_slot<'a>(place: &'a mut Place, name: &str) -> Option<&'a mut Option<String>> {
    Some(match name {
        "city" => &mut place.city,
        "state" => &mut place.state,
        "country" => &mut place.country,
        "country_code" => &mut place.country_code,
        "location" => &mut place.location,
        _ => return None,
    })
}

pub(crate) fn iptc_slot<'a>(iptc: &'a mut Iptc, name: &str) -> Option<&'a mut Option<String>> {
    Some(match name {
        "description" => &mut iptc.description,
        "headline" => &mut iptc.headline,
        "title" => &mut iptc.title,
        "creator" => &mut iptc.creator,
        "copyright" => &mut iptc.copyright,
        "job_id" => &mut iptc.job_id,
        "instructions" => &mut iptc.instructions,
        "source" => &mut iptc.source,
        _ => return None,
    })
}

/// A typed field: trimmed at both ends (a description keeps its inner lines), blank is
/// nothing, and a country code is upper case.
pub(crate) fn clean_text(name: &str, text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some(if name == "country_code" { text.to_uppercase() } else { text.to_owned() })
}

pub(crate) fn geo_point(lat: f64, lon: f64) -> Result<GeoPoint, String> {
    if !(lat.is_finite() && lon.is_finite() && (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)) {
        return Err(format!("{lat}, {lon}: latitude is -90 to 90 and longitude -180 to 180"));
    }
    Ok(GeoPoint { lat, lon, alt: None, origin: GeoOrigin::Manual })
}

/// The op `edit` makes on one photo. The library takes each base from the photo; the
/// bases here are placeholders.
pub(crate) fn op_for(edit: &Edit, photo: &Photo) -> Result<Op, String> {
    Ok(match edit {
        Edit::Rating(value) => Op::SetRating { base: None, value: value.filter(|&v| v > 0) },
        Edit::Color(value) => Op::SetColor { base: None, value: *value },
        Edit::AddKeywords(paths) => Op::AddKeywords { paths: keyword_paths(paths)? },
        Edit::RemoveKeywords(paths) => Op::RemoveKeywords { paths: keyword_paths(paths)? },
        Edit::Place(fields) => {
            let mut value = photo.place.clone();
            for (name, text) in fields {
                *place_slot(&mut value, name).ok_or_else(|| format!("no location field {name:?}"))? =
                    clean_text(name, text);
            }
            Op::SetPlace { base: photo.place.clone(), value }
        }
        Edit::Iptc(fields) => {
            let mut value = photo.iptc.clone();
            for (name, text) in fields {
                *iptc_slot(&mut value, name).ok_or_else(|| format!("no caption field {name:?}"))? =
                    clean_text(name, text);
            }
            Op::SetIptc { base: photo.iptc.clone(), value }
        }
        Edit::Geo(value) => {
            Op::SetGeo { base: photo.geo, value: value.map(|[lat, lon]| geo_point(lat, lon)).transpose()? }
        }
        Edit::AddToAlbum(id) => Op::AddToCollection { collection: CollectionId(id.clone()) },
        Edit::RemoveFromAlbum(id) => Op::RemoveFromCollection { collection: CollectionId(id.clone()) },
    })
}

/// What pasting `fields` copied from `from` does to `to`. Keywords are added
/// (`keywords`) or made the same (`keywords_exact`: the ones `from` lacks go first).
/// `fill` only fills what `to` leaves empty: its own values stay, and keywords are added.
pub(crate) fn paste_ops(from: &Photo, fields: &[String], to: &Photo, fill: bool) -> Result<Vec<Op>, String> {
    let mut removes = Vec::new();
    let mut ops = Vec::new();
    let mut place = to.place.clone();
    let mut iptc = to.iptc.clone();
    for name in fields {
        match name.as_str() {
            "rating" if fill => {
                if to.rating.is_none() && from.rating.is_some() {
                    ops.push(Op::SetRating { base: to.rating, value: from.rating })
                }
            }
            "rating" => ops.push(Op::SetRating { base: to.rating, value: from.rating }),
            "color" if fill => {
                if to.color.is_none() && from.color.is_some() {
                    ops.push(Op::SetColor { base: to.color, value: from.color })
                }
            }
            "color" => ops.push(Op::SetColor { base: to.color, value: from.color }),
            "keywords" | "keywords_exact" => {
                if name == "keywords_exact" && !fill {
                    let gone: Vec<KeywordPath> =
                        to.keywords.iter().filter(|k| !from.keywords.contains(k)).cloned().collect();
                    if !gone.is_empty() {
                        removes.push(Op::RemoveKeywords { paths: gone });
                    }
                }
                let new: Vec<KeywordPath> = if fill {
                    from.keywords.iter().filter(|k| !to.keywords.contains(k)).cloned().collect()
                } else {
                    from.keywords.clone()
                };
                if !new.is_empty() {
                    ops.push(Op::AddKeywords { paths: new });
                }
            }
            "geo" if fill => {
                if to.geo.is_none() && from.geo.is_some() {
                    ops.push(Op::SetGeo { base: to.geo, value: from.geo })
                }
            }
            "geo" => ops.push(Op::SetGeo { base: to.geo, value: from.geo }),
            other => {
                let mut source_place = from.place.clone();
                let mut source_iptc = from.iptc.clone();
                let (slot, value) = if let Some(slot) = place_slot(&mut place, other) {
                    (slot, place_slot(&mut source_place, other).and_then(|v| v.take()))
                } else if let Some(slot) = iptc_slot(&mut iptc, other) {
                    (slot, iptc_slot(&mut source_iptc, other).and_then(|v| v.take()))
                } else {
                    return Err(format!("cannot copy {other:?}"));
                };
                if !fill || slot.is_none() {
                    *slot = value;
                }
            }
        }
    }
    if place != to.place {
        ops.push(Op::SetPlace { base: to.place.clone(), value: place });
    }
    if iptc != to.iptc {
        ops.push(Op::SetIptc { base: to.iptc.clone(), value: iptc });
    }
    // A removal takes the keywords under it too; the adds after it put back any that
    // `from` has.
    removes.extend(ops);
    Ok(removes)
}

/// `best | best2018 ` → `best|best2018`. Refuses names Capture One cannot store.
pub(crate) fn keyword_paths(paths: &[String]) -> Result<Vec<KeywordPath>, String> {
    paths
        .iter()
        .map(|path| {
            let levels: Vec<String> = path.split('|').map(|l| l.trim().to_owned()).collect();
            if levels.iter().any(|l| l.is_empty()) {
                return Err(format!("{path:?}: a keyword level is empty"));
            }
            if levels.iter().any(|l| l.contains(',')) {
                return Err(format!("{path:?}: keyword names cannot contain a comma"));
            }
            Ok(KeywordPath(levels))
        })
        .collect()
}

/// Edits photos in the library and queues the edits for the source. Returns the ops
/// that undo it.
#[tauri::command]
pub(crate) async fn edit(app: State<'_, App>, rows: Vec<u64>, edit: Edit) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library
        .edit_photos(&rows, |_, photo| Ok(vec![op_for(&edit, photo).map_err(anyhow::Error::msg)?]))
        .map_err(text_of)
}

/// Pastes fields copied from one photo (as it was when copied) onto others, as one
/// edit; `fill` only fills fields they leave empty. Returns the ops that undo it.
#[tauri::command]
pub(crate) async fn paste(
    app: State<'_, App>,
    rows: Vec<u64>,
    from: Photo,
    fields: Vec<String>,
    fill: Option<bool>,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let fill = fill.unwrap_or(false);
    s.touched();
    s.library
        .edit_photos(&rows, |_, photo| paste_ops(&from, &fields, photo, fill).map_err(anyhow::Error::msg))
        .map_err(text_of)
}

/// Applies ops returned by [`edit`] (undo and redo).
#[tauri::command]
pub(crate) async fn edit_ops(app: State<'_, App>, changes: Vec<(u64, Op)>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.edit(&changes).map_err(text_of)
}

/// Every keyword in the catalog's tree with how many photos carry it, for completion.
#[tauri::command]
pub(crate) async fn keywords(app: State<'_, App>) -> Result<Vec<(String, u32)>, String> {
    let nodes = app.session()?.library.keywords().map_err(text_of)?;
    Ok(nodes.into_iter().map(|n| (n.path.to_pipe(), n.uses)).collect())
}

/// A keyword tree change from the UI. Paths join levels with `|`.
#[derive(Deserialize)]
pub(crate) enum RemapRequest {
    Rename {
        path: String,
        name: String,
    },
    /// Several keywords into one, existing or new; with one, a replace.
    Join {
        from: Vec<String>,
        into: String,
    },
    /// Under a parent, existing or new; `None` is the top level.
    Group {
        paths: Vec<String>,
        under: Option<String>,
    },
    Ungroup {
        path: String,
    },
}

pub(crate) fn one_path(path: &str) -> Result<KeywordPath, String> {
    Ok(keyword_paths(&[path.to_owned()])?.remove(0))
}

/// Queues a keyword tree change; the library shows it at once. Returns its number, for
/// undo.
#[tauri::command]
pub(crate) async fn remap_keywords(app: State<'_, App>, request: RemapRequest) -> Result<u64, String> {
    let s = app.session()?;
    let remap = match request {
        RemapRequest::Rename { path, name } => {
            let name = name.trim();
            if name.is_empty() || name.contains(['|', ',']) {
                return Err(format!("{name:?}: a name cannot be empty or contain | or ,"));
            }
            KeywordRemap::rename(one_path(&path)?, name)
        }
        RemapRequest::Join { from, into } => KeywordRemap::join(keyword_paths(&from)?, one_path(&into)?),
        RemapRequest::Group { paths, under } => {
            let under = under.as_deref().map(one_path).transpose()?;
            let paths = keyword_paths(&paths)?;
            if let Some(u) = &under
                && paths.iter().any(|p| u.0.starts_with(&p.0))
            {
                return Err("a keyword cannot go under itself or under one of its own keywords".into());
            }
            KeywordRemap::group(paths, under)
        }
        RemapRequest::Ungroup { path } => {
            let group = one_path(&path)?;
            let children: Vec<KeywordPath> = s
                .library
                .keywords()
                .map_err(text_of)?
                .into_iter()
                .map(|n| n.path)
                .filter(|p| p.0.len() == group.0.len() + 1 && p.0.starts_with(&group.0))
                .collect();
            if children.is_empty() {
                return Err(format!("{path:?} has no keywords under it"));
            }
            KeywordRemap::ungroup(group, children)
        }
    };
    s.touched();
    s.library.remap_keywords(remap).map_err(text_of)
}

/// Drops a queued keyword tree change; the photos it touched are read from the source
/// again.
#[tauri::command]
pub(crate) async fn undo_remap(app: AppHandle, seq: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = app.state::<App>().session()?;
        s.touched();
        s.library.undo_remap(seq).map_err(text_of)?;
        run_sync(&app).map(|_| ())
    })
    .await
    .map_err(text)?
}

/// Queued keyword tree changes: number and what they do.
#[tauri::command]
pub(crate) async fn remaps(app: State<'_, App>) -> Result<Vec<(u64, String)>, String> {
    let list = app.session()?.library.remaps().map_err(text_of)?;
    Ok(list.into_iter().map(|(seq, q)| (seq, q.remap.label)).collect())
}

/// What the photos at `rows` have, for the details panel's batch editing: their keywords,
/// albums and places with how many carry each, and each editable field merged.
#[tauri::command]
pub(crate) async fn selection_summary(app: State<'_, App>, rows: Vec<u64>) -> Result<c1index::Selection, String> {
    app.session()?.library.selection(&rows).map_err(text)
}

/// Queues an album change; a new collection with an empty id gets one. Returns its
/// number (for undo) and the change as queued (for redo, which keeps the id).
#[tauri::command]
pub(crate) async fn change_collection(
    app: State<'_, App>,
    mut change: CollectionChange,
) -> Result<(u64, CollectionChange), String> {
    if let CollectionChange::Create { id, .. } = &mut change
        && id.0.is_empty()
    {
        *id = c1index::new_collection_id();
    }
    if let CollectionChange::Create { id, .. } = &change
        && id.local_uuid().is_none()
    {
        return Err(format!("{} is not an id for a new album", id.0));
    }
    let s = app.session()?;
    s.touched();
    let seq = s.library.change_collection(change.clone()).map_err(text_of)?;
    Ok((seq, change))
}

#[tauri::command]
pub(crate) async fn undo_collection(app: State<'_, App>, seq: u64) -> Result<(), String> {
    let s = app.session()?;
    s.touched();
    s.library.undo_collection(seq).map_err(text_of)
}

/// Queued album changes: number, what it does, and the collection it is about.
#[tauri::command]
pub(crate) async fn collection_changes(app: State<'_, App>) -> Result<Vec<(u64, String, String)>, String> {
    let list = app.session()?.library.collection_changes().map_err(text_of)?;
    Ok(list.into_iter().map(|(seq, q)| (seq, q.label, q.change.id().0.clone())).collect())
}

/// How many photos carry any of these keywords (or keywords under them).
#[tauri::command]
pub(crate) async fn keyword_users(app: State<'_, App>, paths: Vec<String>) -> Result<usize, String> {
    let filter = Filter { keywords_under: paths, ..Filter::everything() };
    let options = QueryOptions { limit: Some(0), ..QueryOptions::default() };
    Ok(app.session()?.library.query(&filter, &options).map_err(text_of)?.total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use c1index::group_places;
    use c1model::{AssetId, EditInfo, Exif, FileInfo, PhotoId, SourceId};

    fn photo(n: u32, keywords: &[&str], city: Option<&str>) -> Photo {
        Photo {
            id: PhotoId::new(&SourceId("t".into()), n.to_string()),
            asset: AssetId(n.to_string()),
            variant_index: 0,
            file: FileInfo::default(),
            captured_at: None,
            imported_at: None,
            exif: Exif::default(),
            rating: Some(n as u8),
            color: None,
            keywords: keywords.iter().map(|k| KeywordPath::from_pipe(k)).collect(),
            iptc: Iptc::default(),
            place: Place { city: city.map(str::to_owned), country: Some("Poland".into()), ..Place::default() },
            geo: None,
            collections: vec![],
            edit: EditInfo::default(),
            trashed: false,
        }
    }

    fn fields(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn pasting_takes_only_the_chosen_fields() {
        let from = photo(4, &["street"], Some("Kraków"));
        let to = Photo { place: Place { country: Some("Japan".into()), ..Place::default() }, ..photo(1, &[], None) };
        let ops = paste_ops(&from, &fields(&["rating", "city"]), &to, false).unwrap();
        assert_eq!(ops.len(), 2);
        assert!(matches!(ops[0], Op::SetRating { value: Some(4), .. }));
        let Op::SetPlace { value, .. } = &ops[1] else { panic!("{ops:?}") };
        // The city comes over; their country stays.
        assert_eq!((value.city.as_deref(), value.country.as_deref()), (Some("Kraków"), Some("Japan")));
        // Copying an empty field clears it.
        let ops = paste_ops(&photo(4, &[], None), &fields(&["city"]), &photo(1, &[], Some("Oslo")), false).unwrap();
        let Op::SetPlace { value, .. } = &ops[0] else { panic!("{ops:?}") };
        assert_eq!(value.city, None);
    }

    #[test]
    fn pasting_a_location_onto_its_own_source_changes_nothing() {
        let all = ["country", "country_code", "state", "city", "location", "geo"];
        let from = Photo { geo: Some(geo_point(50.06, 19.94).unwrap()), ..photo(1, &[], Some("Kraków")) };
        // The source among the targets: no place change (the library skips the same GPS).
        let own = paste_ops(&from, &fields(&all), &from, false).unwrap();
        assert!(own.iter().all(|op| matches!(op, Op::SetGeo { base, value } if base == value)));
        // Another photo gets the place and the GPS.
        let ops = paste_ops(&from, &fields(&all), &photo(2, &[], None), false).unwrap();
        assert!(ops.iter().any(|op| matches!(op, Op::SetGeo { value: Some(_), .. })));
        assert!(
            ops.iter().any(|op| matches!(op, Op::SetPlace { value, .. } if value.city.as_deref() == Some("Kraków")))
        );
    }

    #[test]
    fn places_group_whole_and_most_used_first() {
        let city = |c: Option<&str>| photo(1, &[], c).place;
        let groups = group_places(vec![
            (1, city(Some("Kraków"))),
            (2, Place::default()),
            (3, city(Some("Kraków"))),
            (4, city(None)),
            // Only spaces: no location, as the index has it.
            (5, Place { city: Some("  ".into()), ..Place::default() }),
            (6, city(Some("Kraków"))),
        ]);
        let shape: Vec<_> =
            groups.iter().map(|(p, rows)| (p.city.as_deref(), p.country.as_deref(), rows.clone())).collect();
        assert_eq!(shape[0], (Some("Kraków"), Some("Poland"), vec![1, 3, 6]));
        assert_eq!(groups.len(), 3);
        assert!(groups.iter().any(|(p, rows)| *p == Place::default() && rows == &[2, 5]));
    }

    #[test]
    fn keywords_are_added_or_made_the_same() {
        let from = photo(1, &["street", "city|night"], None);
        let to = photo(2, &["street", "b&w"], None);
        let add = paste_ops(&from, &fields(&["keywords"]), &to, false).unwrap();
        assert!(matches!(&add[..], [Op::AddKeywords { .. }]));
        let exact = paste_ops(&from, &fields(&["keywords_exact"]), &to, false).unwrap();
        // The removal first: the adds after it put back anything it takes under it.
        let [Op::RemoveKeywords { paths: gone }, Op::AddKeywords { paths: added }] = &exact[..] else {
            panic!("{exact:?}")
        };
        assert_eq!(gone, &[KeywordPath::from_pipe("b&w")]);
        assert_eq!(added.len(), 2);
        assert!(paste_ops(&from, &fields(&["albums"]), &to, false).is_err());
    }

    #[test]
    fn filling_keeps_what_the_target_has() {
        let from =
            Photo { geo: Some(geo_point(50.0, 19.9).unwrap()), ..photo(4, &["street", "night"], Some("Kraków")) };
        let to =
            Photo { place: Place { city: Some("Oslo".into()), ..Place::default() }, ..photo(1, &["street"], None) };
        let all = fields(&["rating", "color", "keywords_exact", "city", "country", "geo"]);
        let ops = paste_ops(&from, &all, &to, true).unwrap();
        // Their rating stays; the colour is empty on both; keywords only gain.
        let [Op::AddKeywords { paths }, Op::SetGeo { value: Some(_), .. }, Op::SetPlace { value, .. }] = &ops[..]
        else {
            panic!("{ops:?}")
        };
        assert_eq!(paths, &[KeywordPath::from_pipe("night")]);
        assert_eq!((value.city.as_deref(), value.country.as_deref()), (Some("Oslo"), Some("Poland")));
        // An unrated target takes the rating; an empty source never clears.
        let unrated = Photo { rating: None, ..to.clone() };
        assert!(matches!(
            paste_ops(&from, &fields(&["rating"]), &unrated, true).unwrap()[..],
            [Op::SetRating { value: Some(4), .. }]
        ));
        assert!(paste_ops(&photo(4, &[], None), &fields(&["city", "geo"]), &to, true).unwrap().is_empty());
    }

    #[test]
    fn typed_place_fields_are_cleaned() {
        let edit = Edit::Place(BTreeMap::from([("country_code".into(), " pl ".into()), ("city".into(), "  ".into())]));
        let Op::SetPlace { value, .. } = op_for(&edit, &photo(1, &[], Some("Oslo"))).unwrap() else { panic!() };
        assert_eq!((value.country_code.as_deref(), value.city), (Some("PL"), None));
        assert!(op_for(&Edit::Geo(Some([91.0, 0.0])), &photo(1, &[], None)).is_err());
    }
}
