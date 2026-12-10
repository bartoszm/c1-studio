//! Album grades: C1 Studio's own 1–5 stars for a photo within one album, beside the
//! catalog's rating, which is the same in every album. Never written to the source.
//!
//! Kept in their own file (`grades.redb`), like the hidden and bin marks: they outlive the
//! store, which is wiped when the model changes. Photos are named by their key, which a
//! rebuilt store keeps, albums by their id.

use std::collections::HashMap;
use std::path::Path;

use crate::db::OpenControl;
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

/// (album id, photo key) → grade, 1..=5.
const GRADES: TableDefinition<(&str, &str), u8> = TableDefinition::new("grades");

/// Each photo's grades, by photo key: (album id, grade).
pub type Grades = HashMap<String, Vec<(String, u8)>>;

pub struct GradeBook {
    db: Database,
}

impl GradeBook {
    pub fn open(path: &Path, ctl: &OpenControl) -> anyhow::Result<Self> {
        let db = crate::db::open(path, "grades", ctl)?;
        let tx = db.begin_write()?;
        tx.open_table(GRADES)?;
        tx.commit()?;
        Ok(Self { db })
    }

    /// Every grade, by photo key.
    pub fn all(&self) -> anyhow::Result<Grades> {
        let tx = self.db.begin_read()?;
        let mut out = Grades::new();
        for entry in tx.open_table(GRADES)?.iter()? {
            let (k, v) = entry?;
            let (album, key) = k.value();
            out.entry(key.to_owned()).or_default().push((album.to_owned(), v.value()));
        }
        Ok(out)
    }

    /// Grades (`Some`) or ungrades (`None`) photos, by key, in `album`.
    pub fn set(&self, album: &str, grades: &[(String, Option<u8>)]) -> anyhow::Result<()> {
        if grades.is_empty() {
            return Ok(());
        }
        let tx = self.db.begin_write()?;
        {
            let mut table = tx.open_table(GRADES)?;
            for (key, grade) in grades {
                match grade {
                    Some(g) => table.insert((album, key.as_str()), g)?,
                    None => table.remove((album, key.as_str()))?,
                };
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Moves the grades of albums now known by another id (`old → new`), and drops those
    /// of albums gone. Returns the keys of the photos whose grades changed.
    pub fn rename_and_drop(&self, renamed: &[(String, String)], gone: &[String]) -> anyhow::Result<Vec<String>> {
        if renamed.is_empty() && gone.is_empty() {
            return Ok(Vec::new());
        }
        let mut touched = Vec::new();
        let tx = self.db.begin_write()?;
        {
            let mut table = tx.open_table(GRADES)?;
            let mut entries: Vec<(String, String, u8)> = Vec::new();
            for entry in table.iter()? {
                let (k, v) = entry?;
                let (album, key) = k.value();
                entries.push((album.to_owned(), key.to_owned(), v.value()));
            }
            for (album, key, grade) in entries {
                let new = renamed.iter().find(|(old, _)| *old == album).map(|(_, new)| new);
                if new.is_none() && !gone.contains(&album) {
                    continue;
                }
                table.remove((album.as_str(), key.as_str()))?;
                if let Some(new) = new {
                    table.insert((new.as_str(), key.as_str()), grade)?;
                }
                touched.push(key);
            }
        }
        tx.commit()?;
        Ok(touched)
    }
}

/// A photo's grade in `album`.
pub fn grade_in(grades: &[(String, u8)], album: &str) -> Option<u8> {
    grades.iter().find(|(a, _)| a == album).map(|&(_, g)| g)
}

/// The index term for a photo graded `grade` in `album`.
pub fn term(album: &str, grade: u8) -> String {
    format!("{album}#{grade}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_book_keeps_grades_by_album() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("grades.redb");
        let book = GradeBook::open(&path, &Default::default()).unwrap();
        book.set("10", &[("a".into(), Some(4)), ("b".into(), Some(2))]).unwrap();
        book.set("11", &[("a".into(), Some(1))]).unwrap();
        book.set("10", &[("b".into(), None)]).unwrap();
        drop(book);
        let book = GradeBook::open(&path, &Default::default()).unwrap();
        let mut a = book.all().unwrap().remove("a").unwrap();
        a.sort();
        assert_eq!(a, [("10".to_owned(), 4), ("11".to_owned(), 1)]);
        assert!(!book.all().unwrap().contains_key("b"));

        let touched = book.rename_and_drop(&[("10".into(), "20".into())], &["11".into()]).unwrap();
        assert_eq!(touched, ["a", "a"]);
        assert_eq!(book.all().unwrap()["a"], [("20".to_owned(), 4)]);
    }
}
