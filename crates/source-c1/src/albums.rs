//! Writing albums, smart albums and groups, ported from `legacy/c1cat-py/c1cat/collections.py`.
//!
//! A collection is a `ZCOLLECTION` row. An album's photos are linked twice: the variant
//! in `ZVARIANTINCOLLECTION` and its image in `ZIMAGEINCOLLECTION`, the image link kept
//! while any of its variants is in the album. A smart album stores its rule
//! (`ZSMARTCRITERIA`, see [`crate::smart`]), never members. The root (pk 1) holds the
//! tree and names Capture One's own collections, which are never changed here.
//!
//! An album sorted by hand has `ZSORTORDER` `-` (others: `date`, `date_desc`, `filename`)
//! and shows its photos by `ZIMAGEINCOLLECTIONPROPERTIES.ZMANUALSORTINDEX`, ascending. That
//! table has one row per image, not per variant, so the variants of one image share a place.
//! Rows of images no longer in the album are ignored, even when their numbers repeat a
//! member's, and gaps are fine: Capture One renumbers only the members when the user drags
//! one. Checked in Capture One 16.9.1 on a copy of a catalog: an album switched from
//! `filename` to `-` with rows written here (`ZCOLLAPSED` 1, numbers 0..n-1) showed that
//! order, and so did numbers rewritten in an album already sorted by hand.

use std::cmp::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use c1model::change::collection_problem;
use c1model::source::Result;
use c1model::{Collection, CollectionChange, CollectionId, CollectionKind, SourceError};
use rusqlite::{Connection, OptionalExtension, params};

use crate::catalog::db_err;
use crate::{extract, smart};

const ROOT: i64 = 1;
const ENT_ALBUM: i64 = 2;
const ENT_SMART: i64 = 5;
const ENT_PROJECT: i64 = 7;
const ENT_GROUP: i64 = 8;
const ENT_IMAGE_IN_COLLECTION_PROPERTIES: i64 = 41;
const ENT_IMAGE_IN_COLLECTION: i64 = 47;
const ENT_VARIANT_IN_COLLECTION: i64 = 48;

// Copied byte for byte from a collection Capture One made (CRLF line ends included).
const DEFAULT_SEARCH: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<MatchOperator Kind=\"AND\">\r\n  \
    <MatchOperator Kind=\"OR\">\r\n    <Condition Enabled=\"NO\">\r\n      <Key>ANY</Key>\r\n      \
    <Operator>6</Operator>\r\n      <Criterion></Criterion>\r\n    </Condition>\r\n  </MatchOperator>\r\n\
    </MatchOperator>";
const DEFAULT_FILTER: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<MatchOperator Kind=\"AND\" />";

fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// The row of a collection: its own pk, or for one made in the app, the row written
/// with its uuid. `None` when there is no such row.
pub(crate) fn resolve(con: &Connection, id: &CollectionId) -> Result<Option<i64>> {
    let found = match id.local_uuid() {
        Some(uuid) => con.query_row("SELECT Z_PK FROM ZCOLLECTION WHERE ZUUID = ?1", [uuid], |r| r.get(0)),
        None => {
            let Ok(pk) = id.0.parse::<i64>() else { return Ok(None) };
            con.query_row("SELECT Z_PK FROM ZCOLLECTION WHERE Z_PK = ?1", [pk], |r| r.get(0))
        }
    };
    found.optional().map_err(db_err)
}

fn row(con: &Connection, id: &CollectionId) -> Result<i64> {
    resolve(con, id)?.ok_or_else(|| SourceError::Other(format!("collection {} is gone", id.0)))
}

/// The catalog's collections as they will be once `earlier` changes are written.
pub(crate) fn after(con: &Connection, earlier: &[CollectionChange]) -> Result<Vec<Collection>> {
    let mut all = extract::load_collections(con)?;
    for change in earlier {
        change.apply_to(&mut all);
    }
    Ok(all)
}

/// Why `change` cannot be written after `earlier`, or `None` if it can.
pub(crate) fn check(
    con: &Connection,
    earlier: &[CollectionChange],
    change: &CollectionChange,
) -> Result<Option<String>> {
    Ok(collection_problem(&after(con, earlier)?, change))
}

/// Writes one change. Collections made earlier in the same write are found by uuid.
pub(crate) fn write(con: &Connection, change: &CollectionChange) -> Result<()> {
    match change {
        CollectionChange::Create { id, name, kind, parent, rule } => {
            let uuid = id.local_uuid().ok_or_else(|| SourceError::Other(format!("{} is not a new id", id.0)))?;
            let parent = match parent {
                Some(p) => row(con, p)?,
                None => ROOT,
            };
            let (ent, criteria) = match (kind, rule) {
                (CollectionKind::Album, _) => (ENT_ALBUM, None),
                (CollectionKind::Group, _) => (ENT_GROUP, None),
                (CollectionKind::Smart, Some(rule)) => {
                    (ENT_SMART, Some(smart::criteria(rule).map_err(SourceError::Other)?))
                }
                _ => return Err(SourceError::Other(format!("cannot make a {kind:?} without what it needs"))),
            };
            create(con, uuid, name, ent, parent, criteria.as_deref())?;
        }
        CollectionChange::Rename { id, name } => {
            let pk = row(con, id)?;
            con.execute("UPDATE ZCOLLECTION SET ZNAME = ?1 WHERE Z_PK = ?2", params![name, pk]).map_err(db_err)?;
            touch(con, pk)?;
        }
        CollectionChange::SetRule { id, rule } => {
            let pk = row(con, id)?;
            let criteria = smart::criteria(rule).map_err(SourceError::Other)?;
            con.execute("UPDATE ZCOLLECTION SET ZSMARTCRITERIA = ?1 WHERE Z_PK = ?2", params![criteria, pk])
                .map_err(db_err)?;
            touch(con, pk)?;
        }
        CollectionChange::Move { id, parent } => {
            let pk = row(con, id)?;
            let parent = match parent {
                Some(p) => row(con, p)?,
                None => ROOT,
            };
            con.execute(
                "UPDATE ZCOLLECTION SET ZPARENT = ?1, ZCOLLECTIONINDEX = ?2 WHERE Z_PK = ?3",
                params![parent, next_index(con, parent)?, pk],
            )
            .map_err(db_err)?;
            follow(con, pk)?;
            touch(con, pk)?;
        }
        CollectionChange::SetOrder { id, .. } => {
            return Err(SourceError::Other(format!(
                "the order of album {} is written after its photos, with the variants it names",
                id.0
            )));
        }
        CollectionChange::Delete { id } => {
            let pk = row(con, id)?;
            // Children first, as the Python `album delete --force-children` does.
            let mut all = vec![pk];
            let mut i = 0;
            while i < all.len() {
                let mut stmt = con.prepare_cached("SELECT Z_PK FROM ZCOLLECTION WHERE ZPARENT = ?1").map_err(db_err)?;
                let children: Vec<i64> = stmt
                    .query_map([all[i]], |r| r.get(0))
                    .map_err(db_err)?
                    .collect::<rusqlite::Result<_>>()
                    .map_err(db_err)?;
                all.extend(children);
                i += 1;
            }
            for pk in all.into_iter().rev() {
                delete(con, pk)?;
            }
        }
    }
    Ok(())
}

/// Inserts a collection row as the Python `create` does; Z_PK is a rowid alias, so
/// SQLite assigns it.
fn create(con: &Connection, uuid: &str, name: &str, ent: i64, parent: i64, smart: Option<&str>) -> Result<i64> {
    let project = project_for(con, parent)?;
    let index = next_index(con, parent)?;
    let now = unix_now();
    con.execute(
        "INSERT INTO ZCOLLECTION (Z_ENT, ZUUID, ZNAME, ZPARENT, ZPROJECT, ZDOCUMENT,
           ZCOLLECTIONINDEX, ZCOLLAPSED, ZSORTORDER, ZDATECREATED, ZDATEMODIFIED,
           ZCONTENTMODIFIEDDATE, ZSERVEDBYCAPTUREPILOT, ZCAPTURECOLLECTIONOPTIONS,
           ZPROCESSCOLLECTIONOPTIONS, ZSEARCHCRITERIA, ZFILTERCRITERIA, ZSMARTCRITERIA)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, 1, 'date', ?7, ?7, ?7, 0, 0, 0, ?8, ?9, ?10)",
        params![ent, uuid, name, parent, project, index, now, DEFAULT_SEARCH, DEFAULT_FILTER, smart],
    )
    .map_err(db_err)?;
    Ok(con.last_insert_rowid())
}

/// The project a collection in `parent` belongs to: the parent if it is one, else the
/// parent's own (the root, a project, for the top level).
fn project_for(con: &Connection, parent: i64) -> Result<i64> {
    let (parent_project, parent_ent): (Option<i64>, i64) = con
        .query_row("SELECT ZPROJECT, Z_ENT FROM ZCOLLECTION WHERE Z_PK = ?1", [parent], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| SourceError::Other(format!("parent collection {parent} does not exist")))?;
    Ok(if parent_ent == ENT_PROJECT { parent } else { parent_project.filter(|p| *p != -1).unwrap_or(ROOT) })
}

/// After `parent` and after the last of its collections. Capture One numbers a
/// collection past its parent (the parent's number + 1 + its place among its siblings)
/// and leaves one numbered at or before its parent out of the tree.
fn next_index(con: &Connection, parent: i64) -> Result<i64> {
    con.query_row(
        "SELECT MAX(COALESCE((SELECT ZCOLLECTIONINDEX FROM ZCOLLECTION WHERE Z_PK = ?1), -1),
                    COALESCE((SELECT MAX(ZCOLLECTIONINDEX) FROM ZCOLLECTION WHERE ZPARENT = ?1), -1)) + 1",
        [parent],
        |r| r.get(0),
    )
    .map_err(db_err)
}

/// Brings everything under `pk` in line with where `pk` now is: each collection takes
/// its parent's project, and the children of each are numbered after it, in the order
/// they had.
fn follow(con: &Connection, pk: i64) -> Result<()> {
    let mut todo = vec![pk];
    while let Some(pk) = todo.pop() {
        let (parent, index): (i64, i64) = con
            .query_row("SELECT ZPARENT, COALESCE(ZCOLLECTIONINDEX, -1) FROM ZCOLLECTION WHERE Z_PK = ?1", [pk], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .map_err(db_err)?;
        con.execute("UPDATE ZCOLLECTION SET ZPROJECT = ?1 WHERE Z_PK = ?2", params![project_for(con, parent)?, pk])
            .map_err(db_err)?;
        let children: Vec<i64> = con
            .prepare_cached("SELECT Z_PK FROM ZCOLLECTION WHERE ZPARENT = ?1 ORDER BY ZCOLLECTIONINDEX, Z_PK")
            .and_then(|mut s| s.query_map([pk], |r| r.get(0))?.collect())
            .map_err(db_err)?;
        for (n, &child) in children.iter().enumerate() {
            con.execute(
                "UPDATE ZCOLLECTION SET ZCOLLECTIONINDEX = ?1 WHERE Z_PK = ?2",
                params![index + 1 + n as i64, child],
            )
            .map_err(db_err)?;
        }
        todo.extend(children);
    }
    Ok(())
}

/// Puts back after their parent the user's collections numbered at or before it, as
/// builds before this one wrote them; Capture One does not show them. They go after
/// their last sibling, in the order they had, and what is under them follows. Their
/// siblings keep their numbers. Returns how many were out of place.
pub(crate) fn repair_order(con: &Connection) -> Result<usize> {
    let mut fixed = 0;
    // A parent at a time: placing its collections again may mend others under them.
    while let Some(parent) = con
        .query_row(
            &format!("SELECT p.Z_PK {OUT_OF_ORDER} ORDER BY p.Z_PK LIMIT 1"),
            params![ENT_ALBUM, ENT_SMART, ENT_PROJECT, ENT_GROUP],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(db_err)?
    {
        let out: Vec<i64> = con
            .prepare(&format!("SELECT c.Z_PK {OUT_OF_ORDER} AND p.Z_PK = ?5 ORDER BY c.ZCOLLECTIONINDEX, c.Z_PK"))
            .and_then(|mut s| {
                s.query_map(params![ENT_ALBUM, ENT_SMART, ENT_PROJECT, ENT_GROUP, parent], |r| r.get(0))?.collect()
            })
            .map_err(db_err)?;
        let first = next_index(con, parent)?;
        for (n, &pk) in out.iter().enumerate() {
            con.execute("UPDATE ZCOLLECTION SET ZCOLLECTIONINDEX = ?1 WHERE Z_PK = ?2", params![first + n as i64, pk])
                .map_err(db_err)?;
            follow(con, pk)?;
        }
        fixed += out.len();
    }
    Ok(fixed)
}

/// The user's collections numbered at or before their parent (`c`, under `p`).
const OUT_OF_ORDER: &str = "FROM ZCOLLECTION c JOIN ZCOLLECTION p ON p.Z_PK = c.ZPARENT
     WHERE c.Z_ENT IN (?1, ?2, ?3, ?4) AND COALESCE(c.ZCOLLECTIONINDEX, -1) <= COALESCE(p.ZCOLLECTIONINDEX, -1)";

fn touch(con: &Connection, pk: i64) -> Result<()> {
    con.execute(
        "UPDATE ZCOLLECTION SET ZDATEMODIFIED = ?1, ZCONTENTMODIFIEDDATE = ?1 WHERE Z_PK = ?2",
        params![unix_now(), pk],
    )
    .map_err(db_err)?;
    Ok(())
}

/// Removes one collection and everything that points at it: its photo links, the
/// selection Capture One remembers for it, and the document's "selected collection"
/// (which moves to All Images). The photos themselves are not touched.
fn delete(con: &Connection, pk: i64) -> Result<()> {
    for sql in [
        "DELETE FROM ZIMAGEINCOLLECTION WHERE ZCOLLECTION = ?1",
        "DELETE FROM ZVARIANTINCOLLECTION WHERE ZCOLLECTION = ?1",
        "DELETE FROM ZIMAGEINCOLLECTIONPROPERTIES WHERE ZCOLLECTION = ?1",
        "DELETE FROM ZSELECTEDVARIANTS WHERE ZSELECTEDINCOLLECTIONS = ?1",
        "DELETE FROM ZCOMPAREVARIANTS WHERE ZCOMPAREINCOLLECTIONS = ?1",
        "UPDATE ZDOCUMENTCONTENT SET ZSELECTEDCOLLECTION =
           (SELECT ZALLIMAGESCOLLECTION FROM ZCOLLECTION WHERE Z_PK = 1) WHERE ZSELECTEDCOLLECTION = ?1",
        "DELETE FROM ZCOLLECTION WHERE Z_PK = ?1",
    ] {
        con.execute(sql, [pk]).map_err(db_err)?;
    }
    Ok(())
}

pub(crate) fn is_member(con: &Connection, collection: i64, variant: i64) -> Result<bool> {
    con.prepare_cached("SELECT 1 FROM ZVARIANTINCOLLECTION WHERE ZCOLLECTION = ?1 AND ZVARIANT = ?2")
        .and_then(|mut s| s.exists(params![collection, variant]))
        .map_err(db_err)
}

/// Links variants (and their images) into an album.
pub(crate) fn add_members(con: &Connection, collection: i64, variants: &[i64]) -> Result<()> {
    for &variant in variants {
        let Some(image) = image_of(con, variant)? else { continue };
        con.prepare_cached("INSERT OR IGNORE INTO ZIMAGEINCOLLECTION (Z_ENT, ZCOLLECTION, ZIMAGE) VALUES (?1, ?2, ?3)")
            .and_then(|mut s| s.execute(params![ENT_IMAGE_IN_COLLECTION, collection, image]))
            .map_err(db_err)?;
        con.prepare_cached(
            "INSERT OR IGNORE INTO ZVARIANTINCOLLECTION (Z_ENT, ZCOLLECTION, ZVARIANT) VALUES (?1, ?2, ?3)",
        )
        .and_then(|mut s| s.execute(params![ENT_VARIANT_IN_COLLECTION, collection, variant]))
        .map_err(db_err)?;
    }
    touch(con, collection)
}

/// Unlinks variants. An image link (and its properties row) goes only when the image's
/// last variant leaves the album.
pub(crate) fn remove_members(con: &Connection, collection: i64, variants: &[i64]) -> Result<()> {
    for &variant in variants {
        let Some(image) = image_of(con, variant)? else { continue };
        con.prepare_cached("DELETE FROM ZVARIANTINCOLLECTION WHERE ZCOLLECTION = ?1 AND ZVARIANT = ?2")
            .and_then(|mut s| s.execute(params![collection, variant]))
            .map_err(db_err)?;
        let remaining: i64 = con
            .prepare_cached(
                "SELECT COUNT(*) FROM ZVARIANTINCOLLECTION vc JOIN ZVARIANT v ON v.Z_PK = vc.ZVARIANT
                  WHERE vc.ZCOLLECTION = ?1 AND v.ZIMAGE = ?2",
            )
            .and_then(|mut s| s.query_row(params![collection, image], |r| r.get(0)))
            .map_err(db_err)?;
        if remaining == 0 {
            for sql in [
                "DELETE FROM ZIMAGEINCOLLECTION WHERE ZCOLLECTION = ?1 AND ZIMAGE = ?2",
                "DELETE FROM ZIMAGEINCOLLECTIONPROPERTIES WHERE ZCOLLECTION = ?1 AND ZIMAGE = ?2",
            ] {
                con.prepare_cached(sql).and_then(|mut s| s.execute(params![collection, image])).map_err(db_err)?;
            }
        }
    }
    touch(con, collection)
}

/// `ZSORTORDER` of an album sorted by hand.
const MANUAL: &str = "-";

/// Whether the catalog has what an order by hand is written to: the sort column of a
/// collection, and the table of each image's place in it.
pub(crate) fn can_order(con: &Connection) -> Result<bool> {
    let columns = |table: &str, wanted: &[&str]| -> Result<bool> {
        let found: i64 = con
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name IN ({})",
                    wanted.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(", ")
                ),
                [],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        Ok(found == wanted.len() as i64)
    };
    Ok(columns("ZCOLLECTION", &["ZSORTORDER"])?
        && columns(
            "ZIMAGEINCOLLECTIONPROPERTIES",
            &["Z_ENT", "ZCOLLECTION", "ZIMAGE", "ZCOLLAPSED", "ZMANUALSORTINDEX"],
        )?)
}

/// An album's members (variants) in order, and how it sorts the album (`-` by hand).
///
/// By hand, this is Capture One's order (checked): by each image's number. For the rest it is
/// one rule of this app's, which `set_order` writes as numbers for the members not listed.
/// That Capture One shows an album sorted by date or file name the same way is not checked,
/// so the rule is kept simple and fixed:
/// - by hand: by number; images with none (or -1) after them, as by `date`;
/// - `date`: by capture date, oldest first; `date_desc`: newest first; undated photos last
///   either way (and any other sort is taken as `date`);
/// - `filename`: by file name, letters' case ignored;
/// - ties: by file name (case ignored), then by image, then by the variants' own order.
pub(crate) fn order(con: &Connection, collection: i64) -> Result<(String, Vec<i64>)> {
    let sort: Option<String> = con
        .query_row("SELECT ZSORTORDER FROM ZCOLLECTION WHERE Z_PK = ?1", [collection], |r| r.get(0))
        .map_err(db_err)?;
    let sort = sort.unwrap_or_default();
    struct Member {
        variant: i64,
        image: i64,
        index: Option<i64>,
        date: Option<f64>,
        name: String,
        nth: i64,
    }
    let mut members: Vec<Member> = con
        .prepare(
            "SELECT v.Z_PK, v.ZIMAGE, p.ZMANUALSORTINDEX, i.ZEXP_DATE, COALESCE(i.ZIMAGEFILENAME, ''), COALESCE(v.ZINDEX, 0)
               FROM ZVARIANTINCOLLECTION vc
               JOIN ZVARIANT v ON v.Z_PK = vc.ZVARIANT
               JOIN ZIMAGE i ON i.Z_PK = v.ZIMAGE
               LEFT JOIN ZIMAGEINCOLLECTIONPROPERTIES p ON p.ZCOLLECTION = vc.ZCOLLECTION AND p.ZIMAGE = v.ZIMAGE
              WHERE vc.ZCOLLECTION = ?1",
        )
        .and_then(|mut s| {
            s.query_map([collection], |r| {
                Ok(Member {
                    variant: r.get(0)?,
                    image: r.get(1)?,
                    index: r.get::<_, Option<i64>>(2)?.filter(|i| *i >= 0),
                    date: r.get(3)?,
                    name: r.get::<_, String>(4)?.to_lowercase(),
                    nth: r.get(5)?,
                })
            })?
            .collect()
        })
        .map_err(db_err)?;
    // A catalog with two rows for one image (no unique index) joins each variant twice.
    members.sort_by_key(|m| (m.variant, m.index.is_none(), m.index));
    members.dedup_by_key(|m| m.variant);
    // Dated photos by their date (newest first for `date_desc`); undated ones after them,
    // whichever way.
    let dated = |a: &Member, b: &Member, newest_first: bool| match (a.date, b.date) {
        (Some(x), Some(y)) if newest_first => y.total_cmp(&x),
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    members.sort_by(|a, b| {
        let by_sort = match sort.as_str() {
            MANUAL => (a.index.is_none(), a.index).cmp(&(b.index.is_none(), b.index)).then(dated(a, b, false)),
            "filename" => Ordering::Equal,
            "date_desc" => dated(a, b, true),
            _ => dated(a, b, false),
        };
        by_sort
            .then(a.name.cmp(&b.name))
            .then(a.image.cmp(&b.image))
            .then(a.nth.cmp(&b.nth))
            .then(a.variant.cmp(&b.variant))
    });
    Ok((sort, members.into_iter().map(|m| m.variant).collect()))
}

/// Sorts an album by hand: the images of `variants` first, in that order (an image once,
/// where its first variant listed puts it; variants of other albums' photos are left
/// out), then its other members in the order they are shown now ([`order`]). Every member
/// image is numbered 0..n-1. Rows for images no longer in the album are deleted: Capture
/// One ignores them, and they would only make the album's numbers harder to read.
pub(crate) fn set_order(con: &Connection, collection: i64, variants: &[i64]) -> Result<()> {
    let (_, shown) = order(con, collection)?;
    let mut members: Vec<i64> = Vec::with_capacity(shown.len());
    let mut member = std::collections::HashSet::with_capacity(shown.len());
    for &variant in &shown {
        if let Some(image) = image_of(con, variant)?
            && member.insert(image)
        {
            members.push(image);
        }
    }
    let mut images: Vec<i64> = Vec::with_capacity(members.len());
    let mut placed = std::collections::HashSet::new();
    for &variant in variants {
        if let Some(image) = image_of(con, variant)?
            && member.contains(&image)
            && placed.insert(image)
        {
            images.push(image);
        }
    }
    images.extend(members.into_iter().filter(|image| !placed.contains(image)));
    con.execute(
        "DELETE FROM ZIMAGEINCOLLECTIONPROPERTIES WHERE ZCOLLECTION = ?1 AND ZIMAGE NOT IN (
           SELECT v.ZIMAGE FROM ZVARIANTINCOLLECTION vc JOIN ZVARIANT v ON v.Z_PK = vc.ZVARIANT
            WHERE vc.ZCOLLECTION = ?1)",
        [collection],
    )
    .map_err(db_err)?;
    for (index, &image) in images.iter().enumerate() {
        // Not an upsert: a catalog without the unique index would refuse ON CONFLICT.
        let updated = con
            .prepare_cached(
                "UPDATE ZIMAGEINCOLLECTIONPROPERTIES SET ZMANUALSORTINDEX = ?3 WHERE ZCOLLECTION = ?1 AND ZIMAGE = ?2",
            )
            .and_then(|mut s| s.execute(params![collection, image, index as i64]))
            .map_err(db_err)?;
        if updated == 0 {
            con.prepare_cached(
                "INSERT INTO ZIMAGEINCOLLECTIONPROPERTIES (Z_ENT, ZCOLLECTION, ZIMAGE, ZCOLLAPSED, ZMANUALSORTINDEX)
                 VALUES (?1, ?2, ?3, 1, ?4)",
            )
            .and_then(|mut s| s.execute(params![ENT_IMAGE_IN_COLLECTION_PROPERTIES, collection, image, index as i64]))
            .map_err(db_err)?;
        }
    }
    con.execute("UPDATE ZCOLLECTION SET ZSORTORDER = ?1 WHERE Z_PK = ?2", params![MANUAL, collection])
        .map_err(db_err)?;
    touch(con, collection)
}

fn image_of(con: &Connection, variant: i64) -> Result<Option<i64>> {
    con.prepare_cached("SELECT ZIMAGE FROM ZVARIANT WHERE Z_PK = ?1")
        .and_then(|mut s| s.query_row([variant], |r| r.get(0)).optional())
        .map_err(db_err)
}

/// Variant links with no image link, and image links with no variant link, in one
/// collection. Capture One's own catalogs carry both, so this is a measurement: a write
/// must not raise either.
pub(crate) fn dangling(con: &Connection, collection: i64) -> Result<(i64, i64)> {
    let variants = con
        .query_row(
            "SELECT COUNT(*) FROM ZVARIANTINCOLLECTION vc JOIN ZVARIANT v ON v.Z_PK = vc.ZVARIANT
              WHERE vc.ZCOLLECTION = ?1 AND NOT EXISTS (SELECT 1 FROM ZIMAGEINCOLLECTION ic
                    WHERE ic.ZCOLLECTION = vc.ZCOLLECTION AND ic.ZIMAGE = v.ZIMAGE)",
            [collection],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    let images = con
        .query_row(
            "SELECT COUNT(*) FROM ZIMAGEINCOLLECTION ic
              WHERE ic.ZCOLLECTION = ?1 AND NOT EXISTS (SELECT 1 FROM ZVARIANTINCOLLECTION vc
                    JOIN ZVARIANT v ON v.Z_PK = vc.ZVARIANT
                    WHERE vc.ZCOLLECTION = ic.ZCOLLECTION AND v.ZIMAGE = ic.ZIMAGE)",
            [collection],
            |r| r.get(0),
        )
        .map_err(db_err)?;
    Ok((variants, images))
}

#[cfg(test)]
mod tests {
    use c1model::{Change, Condition, Op, PhotoId, SmartRule, SourceId};

    use super::*;
    use crate::write::tests::fixture;
    use crate::write::{plan, write as write_plan};

    fn pk(p: &PhotoId) -> Result<i64> {
        Ok(p.ext.parse().unwrap())
    }

    fn member(variant: i64, c: &CollectionId, add: bool) -> Change {
        let collection = c.clone();
        let op = if add { Op::AddToCollection { collection } } else { Op::RemoveFromCollection { collection } };
        Change { photo: PhotoId::new(&SourceId("t".into()), variant.to_string()), op }
    }

    fn create(id: &CollectionId, name: &str, kind: CollectionKind, parent: Option<&CollectionId>) -> CollectionChange {
        let rule = (kind == CollectionKind::Smart)
            .then(|| SmartRule { match_all: true, conditions: vec![Condition::KeywordContains("street".into())] });
        CollectionChange::Create { id: id.clone(), name: name.into(), kind, parent: parent.cloned(), rule }
    }

    fn links(con: &Connection, collection: i64) -> (Vec<i64>, Vec<i64>) {
        let list = |sql: &str| -> Vec<i64> {
            let mut stmt = con.prepare(sql).unwrap();
            stmt.query_map([collection], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
        };
        (
            list("SELECT ZVARIANT FROM ZVARIANTINCOLLECTION WHERE ZCOLLECTION = ?1 ORDER BY 1"),
            list("SELECT ZIMAGE FROM ZIMAGEINCOLLECTION WHERE ZCOLLECTION = ?1 ORDER BY 1"),
        )
    }

    /// Collections Capture One would leave out: numbered at or before their parent.
    fn out_of_order(con: &Connection) -> Vec<i64> {
        let mut stmt = con
            .prepare(
                "SELECT c.Z_PK FROM ZCOLLECTION c JOIN ZCOLLECTION p ON p.Z_PK = c.ZPARENT
                  WHERE COALESCE(c.ZCOLLECTIONINDEX, -1) <= COALESCE(p.ZCOLLECTIONINDEX, -1) ORDER BY 1",
            )
            .unwrap();
        stmt.query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
    }

    #[test]
    fn put_back_after_their_parent_as_capture_one_numbers_them() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        // As earlier builds left a catalog: a group made at the top level with an album
        // made in it and one moved into it, both numbered before it, and a group of
        // Capture One's own that is fine.
        con.execute_batch(
            "INSERT INTO ZCOLLECTION (Z_ENT, Z_PK, ZNAME, ZPARENT, ZPROJECT, ZDOCUMENT, ZCOLLECTIONINDEX) VALUES
               (8, 40, 'fuji', 1, 1, 1, 8), (2, 41, 'kept', 40, 1, 1, 9),
               (8, 913, 'konkursy', 1, 1, 1, 23), (2, 914, 'made', 913, 1, 1, 5), (8, 892, 'moved', 913, 1, 1, 7),
               (2, 893, 'inside moved', 892, 1, 1, 8);",
        )
        .unwrap();
        assert_eq!(out_of_order(&con), vec![892, 914]);
        let index = |pk: i64| -> i64 {
            con.query_row("SELECT ZCOLLECTIONINDEX FROM ZCOLLECTION WHERE Z_PK = ?1", [pk], |r| r.get(0)).unwrap()
        };
        assert_eq!(repair_order(&con).unwrap(), 2);
        assert_eq!(repair_order(&con).unwrap(), 0);
        assert_eq!(out_of_order(&con), Vec::<i64>::new());
        // In the order they had, after the group, with what is inside following.
        assert_eq!([index(913), index(914), index(892), index(893)], [23, 24, 25, 26]);
        assert_eq!([index(40), index(41)], [8, 9], "Capture One's own are not touched");

        // Any write mends a catalog left like that.
        con.execute("UPDATE ZCOLLECTION SET ZCOLLECTIONINDEX = 0 WHERE Z_PK = 914", []).unwrap();
        let p = plan(&con, &[], &[], &[member(1, &CollectionId("41".into()), true)], pk).unwrap();
        write_plan(&mut con, &p, pk).unwrap();
        assert_eq!(out_of_order(&con), Vec::<i64>::new());
    }

    #[test]
    fn made_filled_and_deleted_as_python_does() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        let (group, album, smart) =
            (CollectionId::new_local("g-1"), CollectionId::new_local("a-1"), CollectionId::new_local("s-1"));
        let made = [
            create(&group, "trips", CollectionKind::Group, None),
            create(&album, "japan", CollectionKind::Album, Some(&group)),
            create(&smart, "street", CollectionKind::Smart, None),
        ];
        let mut p =
            plan(&con, &[], &made, &[member(1, &album, true), member(2, &album, true), member(3, &smart, true)], pk)
                .unwrap();
        assert_eq!((p.apply.len(), p.conflicts.len()), (2, 1));
        p.collections = made.to_vec();
        assert_eq!(write_plan(&mut con, &p, pk).unwrap(), 5);

        let g = resolve(&con, &group).unwrap().unwrap();
        let a = resolve(&con, &album).unwrap().unwrap();
        let s = resolve(&con, &smart).unwrap().unwrap();
        let row = |pk: i64| -> (i64, String, i64, i64, i64, String, Option<String>) {
            con.query_row(
                "SELECT Z_ENT, ZNAME, ZPARENT, ZPROJECT, ZCOLLECTIONINDEX, ZSORTORDER, ZSMARTCRITERIA FROM ZCOLLECTION
                  WHERE Z_PK = ?1",
                [pk],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .unwrap()
        };
        // Top level is under the root (a project), so its project is the root. Each is
        // numbered after its parent and its earlier siblings.
        assert_eq!(row(g), (ENT_GROUP, "trips".into(), ROOT, ROOT, 1, "date".into(), None));
        assert_eq!(row(a), (ENT_ALBUM, "japan".into(), g, ROOT, 2, "date".into(), None));
        let (ent, _, parent, _, index, _, xml) = row(s);
        assert_eq!((ent, parent, index), (ENT_SMART, ROOT, 2));
        assert_eq!(out_of_order(&con), Vec::<i64>::new());
        assert!(xml.unwrap().contains("<Criterion>street</Criterion>"));
        assert_eq!(links(&con, a), (vec![1, 2], vec![1, 2]));

        // Out again: the image link goes with its last variant.
        let a_id = CollectionId(a.to_string());
        let p = plan(&con, &[], &[], &[member(2, &a_id, false), member(3, &a_id, false)], pk).unwrap();
        assert_eq!((p.apply.len(), p.no_ops.len()), (1, 1));
        write_plan(&mut con, &p, pk).unwrap();
        assert_eq!(links(&con, a), (vec![1], vec![1]));

        // Deleting the group takes the album, its links, and what pointed at it.
        con.execute("UPDATE ZDOCUMENTCONTENT SET ZSELECTEDCOLLECTION = ?1", [a]).unwrap();
        let delete = [CollectionChange::Delete { id: CollectionId(g.to_string()) }];
        let mut p = plan(&con, &[], &delete, &[], pk).unwrap();
        p.collections = delete.to_vec();
        write_plan(&mut con, &p, pk).unwrap();
        assert_eq!(resolve(&con, &album).unwrap(), None);
        assert_eq!(resolve(&con, &group).unwrap(), None);
        assert_eq!(links(&con, a), (vec![], vec![]));
        let selected: Option<i64> =
            con.query_row("SELECT ZSELECTEDCOLLECTION FROM ZDOCUMENTCONTENT", [], |r| r.get(0)).unwrap();
        assert_eq!(selected, None, "the fixture's root names no All Images");
    }

    #[test]
    fn moved_into_a_project_and_out_with_what_is_inside() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        con.execute_batch(
            "INSERT INTO ZCOLLECTION (Z_ENT, Z_PK, ZNAME, ZPARENT, ZPROJECT, ZDOCUMENT, ZCOLLECTIONINDEX)
               VALUES (7, 30, 'proj', 1, 1, 1, 1);
             INSERT INTO ZCOLLECTION (Z_ENT, Z_PK, ZNAME, ZPARENT, ZPROJECT, ZDOCUMENT, ZCOLLECTIONINDEX)
               VALUES (2, 31, 'already in it', 30, 30, 1, 2);",
        )
        .unwrap();
        let (group, album) = (CollectionId::new_local("g-1"), CollectionId::new_local("a-1"));
        let made = [
            create(&group, "trips", CollectionKind::Group, None),
            create(&album, "japan", CollectionKind::Album, Some(&group)),
        ];
        let mut p = plan(&con, &[], &made, &[], pk).unwrap();
        p.collections = made.to_vec();
        write_plan(&mut con, &p, pk).unwrap();
        let (g, a) = (resolve(&con, &group).unwrap().unwrap(), resolve(&con, &album).unwrap().unwrap());
        let place = |con: &Connection, pk: i64| -> (i64, i64, i64) {
            con.query_row("SELECT ZPARENT, ZPROJECT, ZCOLLECTIONINDEX FROM ZCOLLECTION WHERE Z_PK = ?1", [pk], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap()
        };
        assert_eq!(place(&con, g), (ROOT, ROOT, 2));
        assert_eq!(place(&con, a), (g, ROOT, 3));

        let moves = |to: Option<&str>| {
            [CollectionChange::Move { id: CollectionId(g.to_string()), parent: to.map(|t| CollectionId(t.into())) }]
        };
        for (to, project, index) in [(Some("30"), 30, 3), (None, ROOT, 2)] {
            let changes = moves(to);
            assert_eq!(check(&con, &[], &changes[0]).unwrap(), None);
            let mut p = plan(&con, &[], &changes, &[], pk).unwrap();
            p.collections = changes.to_vec();
            write_plan(&mut con, &p, pk).unwrap();
            let parent = to.map_or(ROOT, |t| t.parse().unwrap());
            // After what was there, and the album inside follows: to the project, and
            // numbered after the group.
            assert_eq!(place(&con, g), (parent, project, index));
            assert_eq!(place(&con, a), (g, project, index + 1));
            assert_eq!(out_of_order(&con), Vec::<i64>::new());
        }
        // Into an album, or into itself, is refused.
        let bad = CollectionChange::Move { id: CollectionId(g.to_string()), parent: Some(CollectionId(a.to_string())) };
        assert!(check(&con, &[], &bad).unwrap().is_some());
    }

    #[test]
    fn capture_ones_own_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let Some(con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        con.execute_batch(
            "INSERT INTO ZCOLLECTION (Z_ENT, Z_PK, ZNAME, ZPARENT, ZPROJECT, ZDOCUMENT) VALUES (8, 16, 'Recent Imports', 1, 1, 1);
             INSERT INTO ZCOLLECTION (Z_ENT, Z_PK, ZNAME, ZPARENT, ZPROJECT, ZDOCUMENT) VALUES (2, 20, 'import 1', 16, 1, 1);
             UPDATE ZCOLLECTION SET ZLASTIMPORTSCOLLECTION = 16 WHERE Z_PK = 1;",
        )
        .unwrap();
        let all = extract::load_collections(&con).unwrap();
        assert!(all.iter().find(|c| c.id.0 == "16").unwrap().system);
        assert!(!all.iter().find(|c| c.id.0 == "20").unwrap().system);
        let id = |s: &str| CollectionId(s.into());
        assert!(check(&con, &[], &CollectionChange::Delete { id: id("16") }).unwrap().is_some());
        assert!(check(&con, &[], &CollectionChange::Rename { id: id("16"), name: "x".into() }).unwrap().is_some());
        let into = create(&CollectionId::new_local("x"), "x", CollectionKind::Album, Some(&id("16")));
        assert!(check(&con, &[], &into).unwrap().is_some());
        // Albums Capture One made in it are the user's.
        assert!(check(&con, &[], &CollectionChange::Rename { id: id("20"), name: "trip".into() }).unwrap().is_none());
    }

    /// The rows of an album's order: (image, number), by image.
    fn places(con: &Connection, collection: i64) -> Vec<(i64, i64)> {
        let mut stmt = con
            .prepare(
                "SELECT ZIMAGE, ZMANUALSORTINDEX FROM ZIMAGEINCOLLECTIONPROPERTIES WHERE ZCOLLECTION = ?1 ORDER BY ZIMAGE",
            )
            .unwrap();
        stmt.query_map([collection], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(|r| r.unwrap()).collect()
    }

    fn sort_of(con: &Connection, collection: i64) -> String {
        con.query_row("SELECT ZSORTORDER FROM ZCOLLECTION WHERE Z_PK = ?1", [collection], |r| r.get(0)).unwrap()
    }

    fn ordered(id: &CollectionId, variants: &[i64]) -> CollectionChange {
        let photos = variants.iter().map(|v| PhotoId::new(&SourceId("t".into()), v.to_string())).collect();
        CollectionChange::SetOrder { id: id.clone(), photos }
    }

    /// An album "a-1" made with photos `members` in it, as the app writes one; its row.
    fn album_with(con: &mut Connection, members: &[i64]) -> i64 {
        let album = CollectionId::new_local("a-1");
        let made = [create(&album, "story", CollectionKind::Album, None)];
        let adds: Vec<Change> = members.iter().map(|&v| member(v, &album, true)).collect();
        let mut p = plan(con, &[], &made, &adds, pk).unwrap();
        p.collections = made.to_vec();
        write_plan(con, &p, pk).unwrap();
        resolve(con, &album).unwrap().unwrap()
    }

    #[test]
    fn an_album_with_no_places_is_numbered_from_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        assert!(can_order(&con).unwrap());
        let a = album_with(&mut con, &[1, 2, 3]);
        assert_eq!(places(&con, a), vec![]);
        assert_eq!(sort_of(&con, a), "date");
        con.execute("UPDATE ZCOLLECTION SET ZDATEMODIFIED = 0, ZCONTENTMODIFIEDDATE = 0 WHERE Z_PK = ?1", [a]).unwrap();

        let change = [ordered(&CollectionId(a.to_string()), &[3, 1, 2])];
        assert_eq!(check(&con, &[], &change[0]).unwrap(), None);
        let mut p = plan(&con, &[], &change, &[], pk).unwrap();
        p.collections = change.to_vec();
        write_plan(&mut con, &p, pk).unwrap();
        assert_eq!(sort_of(&con, a), "-");
        assert_eq!(places(&con, a), [(1, 1), (2, 2), (3, 0)]);
        assert_eq!(order(&con, a).unwrap(), ("-".to_owned(), vec![3, 1, 2]));
        let (ent, collapsed): (i64, i64) = con
            .query_row("SELECT Z_ENT, ZCOLLAPSED FROM ZIMAGEINCOLLECTIONPROPERTIES WHERE ZIMAGE = 3", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((ent, collapsed), (41, 1));
        let touched: f64 =
            con.query_row("SELECT ZCONTENTMODIFIEDDATE FROM ZCOLLECTION WHERE Z_PK = ?1", [a], |r| r.get(0)).unwrap();
        assert!(touched > 1.0e9, "touched: {touched}");

        // Only one listed: it goes first, the others keep the order they had.
        set_order(&con, a, &[2]).unwrap();
        assert_eq!(order(&con, a).unwrap().1, [2, 3, 1]);
        assert_eq!(places(&con, a), [(1, 2), (2, 0), (3, 1)]);
    }

    #[test]
    fn rows_of_images_no_longer_in_the_album_go() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        let a = album_with(&mut con, &[1, 2, 3]);
        // As Capture One leaves an album: images 4 and 5 left it long ago, one with a
        // number a member has, and a member numbered -1 as unsorted albums have them.
        con.execute_batch(&format!(
            "INSERT INTO ZIMAGEINCOLLECTIONPROPERTIES (Z_ENT, ZCOLLECTION, ZIMAGE, ZCOLLAPSED, ZMANUALSORTINDEX) VALUES
               (41, {a}, 4, 1, 0), (41, {a}, 5, 0, 7), (41, {a}, 2, 0, -1);
             UPDATE ZCOLLECTION SET ZSORTORDER = '-' WHERE Z_PK = {a};"
        ))
        .unwrap();
        // Shown now: none has a number of its own, so by date.
        assert_eq!(order(&con, a).unwrap().1, [1, 2, 3]);
        set_order(&con, a, &[3, 4, 99]).unwrap();
        assert_eq!(places(&con, a), [(1, 1), (2, 2), (3, 0)], "the strangers' rows are gone");
        assert_eq!(order(&con, a).unwrap().1, [3, 1, 2]);
        let collapsed: i64 = con
            .query_row("SELECT ZCOLLAPSED FROM ZIMAGEINCOLLECTIONPROPERTIES WHERE ZIMAGE = 2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(collapsed, 0, "a row there already keeps what else it says");
    }

    #[test]
    fn variants_of_one_image_share_its_place_the_first_listed_deciding() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        let a = album_with(&mut con, &[1, 2, 3]);
        // A second variant of image 1, also in the album.
        con.execute("INSERT INTO ZVARIANT (Z_ENT, Z_PK, ZINDEX, ZIMAGE) VALUES (15, 6, 1, 1)", []).unwrap();
        add_members(&con, a, &[6]).unwrap();
        set_order(&con, a, &[2, 6, 3, 1]).unwrap();
        assert_eq!(places(&con, a), [(1, 1), (2, 0), (3, 2)], "one row per image");
        assert_eq!(order(&con, a).unwrap().1, [2, 1, 6, 3], "the variants together, in their own order");
    }

    #[test]
    fn the_order_is_written_after_the_photos_go_in_and_out() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        // Made, filled and ordered in one write, the order queued before the photos.
        let album = CollectionId::new_local("a-1");
        let made = [create(&album, "story", CollectionKind::Album, None), ordered(&album, &[3, 5, 1])];
        let adds = [member(1, &album, true), member(2, &album, true), member(3, &album, true)];
        let mut p = plan(&con, &[], &made, &adds, pk).unwrap();
        p.collections = made.to_vec();
        assert_eq!(write_plan(&mut con, &p, pk).unwrap(), 5);
        let a = resolve(&con, &album).unwrap().unwrap();
        // 5 is no member, and 2 was not listed: after.
        assert_eq!(order(&con, a).unwrap(), ("-".to_owned(), vec![3, 1, 2]));

        // Again by the catalog's id: 4 in, 3 out, a new order.
        let id = CollectionId(a.to_string());
        let again = [ordered(&id, &[3, 4, 2])];
        let mut p = plan(&con, &[], &again, &[member(4, &id, true), member(3, &id, false)], pk).unwrap();
        p.collections = again.to_vec();
        write_plan(&mut con, &p, pk).unwrap();
        assert_eq!(order(&con, a).unwrap().1, [4, 2, 1]);
        assert_eq!(places(&con, a), [(1, 2), (2, 1), (4, 0)]);
    }

    #[test]
    fn the_rest_follow_the_order_the_album_was_sorted_in() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        let a = album_with(&mut con, &[1, 2, 3, 4]);
        // Newest first: 4, 3, 2, 1 (one a day apart).
        con.execute("UPDATE ZCOLLECTION SET ZSORTORDER = 'date_desc' WHERE Z_PK = ?1", [a]).unwrap();
        assert_eq!(order(&con, a).unwrap().1, [4, 3, 2, 1]);
        set_order(&con, a, &[2]).unwrap();
        assert_eq!(order(&con, a).unwrap().1, [2, 4, 3, 1]);
        // By file name, whatever the dates.
        set_order(&con, a, &[]).unwrap();
        con.execute("UPDATE ZIMAGE SET ZIMAGEFILENAME = 'A.RAF' WHERE Z_PK = 3", []).unwrap();
        con.execute("UPDATE ZCOLLECTION SET ZSORTORDER = 'filename' WHERE Z_PK = ?1", [a]).unwrap();
        assert_eq!(order(&con, a).unwrap().1, [3, 1, 2, 4]);
    }

    #[test]
    fn the_rest_follow_one_rule_undated_last_ties_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        let a = album_with(&mut con, &[1, 2, 3, 4]);
        let sorted = |con: &Connection, how: &str| {
            con.execute("UPDATE ZCOLLECTION SET ZSORTORDER = ?1 WHERE Z_PK = ?2", params![how, a]).unwrap();
            order(con, a).unwrap().1
        };
        // 2 undated: last, oldest first or newest first.
        con.execute("UPDATE ZIMAGE SET ZEXP_DATE = NULL WHERE Z_PK = 2", []).unwrap();
        assert_eq!(sorted(&con, "date"), [1, 3, 4, 2]);
        assert_eq!(sorted(&con, "date_desc"), [4, 3, 1, 2]);
        assert_eq!(sorted(&con, "something new"), [1, 3, 4, 2], "taken as date");
        // 3 and 4 taken at once: by name, case ignored, either way.
        con.execute_batch(
            "UPDATE ZIMAGE SET ZEXP_DATE = (SELECT ZEXP_DATE FROM ZIMAGE WHERE Z_PK = 3) WHERE Z_PK = 4;
             UPDATE ZIMAGE SET ZIMAGEFILENAME = 'B.RAF' WHERE Z_PK = 3;
             UPDATE ZIMAGE SET ZIMAGEFILENAME = 'a.raf' WHERE Z_PK = 4;",
        )
        .unwrap();
        assert_eq!(sorted(&con, "date"), [1, 4, 3, 2]);
        assert_eq!(sorted(&con, "date_desc"), [4, 3, 1, 2]);
        assert_eq!(sorted(&con, "filename"), [4, 3, 1, 2]);
        // Frozen as numbers by an order that lists one: the others as the rule had them.
        assert_eq!(sorted(&con, "date_desc"), [4, 3, 1, 2]);
        set_order(&con, a, &[1]).unwrap();
        assert_eq!(order(&con, a).unwrap().1, [1, 4, 3, 2]);
        // Same name and date: by image.
        con.execute("UPDATE ZIMAGE SET ZIMAGEFILENAME = 'a.raf', ZEXP_DATE = NULL WHERE Z_PK IN (1, 3)", []).unwrap();
        assert_eq!(sorted(&con, "filename"), [1, 3, 4, 2]);
    }

    #[test]
    fn a_catalog_without_the_table_is_not_ordered() {
        let dir = tempfile::tempdir().unwrap();
        let Some(mut con) = fixture(&dir.path().join("c.cocatalogdb")) else { return };
        let a = album_with(&mut con, &[1, 2]);
        con.execute_batch("DROP TABLE ZIMAGEINCOLLECTIONPROPERTIES").unwrap();
        assert!(!can_order(&con).unwrap());
        let change = [ordered(&CollectionId(a.to_string()), &[])];
        let mut p = plan(&con, &[], &change, &[], pk).unwrap();
        p.collections = change.to_vec();
        assert!(matches!(write_plan(&mut con, &p, pk), Err(SourceError::Unsupported(_))));
    }
}
