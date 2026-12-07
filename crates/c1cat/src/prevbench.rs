//! `c1cat bench previews`: what a large preview costs the window, before and after it is
//! kept (`c1index::previews`). For photos with a preview, each is made as the app made it
//! before (`large_image`: the source's preview decoded and encoded every time), then asked
//! of the kept previews three times: the first makes and keeps it, the rest read it back.
//! The kept previews go to a folder of the bench's own, never the app's.

use std::time::{Duration, Instant};

use anyhow::ensure;
use c1index::previews::{Previews, large_image};
use c1model::ImageTier;

use crate::source::Session;

pub fn run(session: &Session, count: usize) -> anyhow::Result<()> {
    if cfg!(debug_assertions) {
        eprintln!("warning: debug build; time with `cargo run --release -p c1cat -- bench previews`");
    }
    let temp = tempfile::tempdir()?;
    let previews = Previews::new(temp.path().join("previews"));
    let source = session.source.as_ref();
    let (mut before, mut first, mut kept) = (Vec::new(), Vec::new(), Vec::new());
    let mut bytes = 0;
    let mut row = 0;
    let rows = session.library.len() * 2 + 100;
    while before.len() < count && row < rows {
        row += 1;
        let Some(id) = session.library.photo_id(row) else { continue };
        if !matches!(source.image(&id, ImageTier::Preview), Ok(Some(_))) {
            continue;
        }
        let started = Instant::now();
        let Ok(Some(made)) = large_image(source, &id, false) else { continue };
        before.push(started.elapsed());
        bytes += made.jpeg.len();
        let started = Instant::now();
        let got = previews.get(source, &id, false)?;
        first.push(started.elapsed());
        ensure!(got.as_ref() == Some(&made), "the preview kept is the one made");
        for _ in 0..2 {
            let started = Instant::now();
            previews.get(source, &id, false)?;
            kept.push(started.elapsed());
        }
    }
    ensure!(!before.is_empty(), "no photo with a preview found");
    println!("{} previews, {:.1} MB of JPEG on average", before.len(), bytes as f64 / before.len() as f64 / 1e6);
    println!("{:<14} {:>6} {:>8} {:>8} {:>8}", "", "count", "p50", "p95", "max");
    row_of("before", &before, "(made every time, as the app did)");
    row_of("first", &first, "(made and kept)");
    row_of("kept", &kept, "(read back)");
    let counts = previews.counts();
    println!("made {}, kept {}; times in ms", counts.made, counts.kept);
    Ok(())
}

fn percentile(times: &[Duration], p: f64) -> f64 {
    let mut ms: Vec<f64> = times.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    ms.sort_by(f64::total_cmp);
    ms[((p / 100.0) * (ms.len() - 1) as f64).round() as usize]
}

fn row_of(name: &str, times: &[Duration], what: &str) {
    let (p50, p95, max) = (percentile(times, 50.0), percentile(times, 95.0), percentile(times, 100.0));
    println!("{name:<14} {:>6} {p50:>8.1} {p95:>8.1} {max:>8.1}  {what}", times.len());
}
