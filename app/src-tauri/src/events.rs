//! The events log: what happened in the background (reading Capture One, writing to it,
//! making thumbnails) and what went wrong, as plain text beside the library, for the user
//! to open. One per catalog; the older half is kept as `events.old.log`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Past this, the log moves aside and a new one starts.
const MAX_BYTES: u64 = 4 << 20;

/// The same error again within this of the last time is counted, not written again.
pub const REPEAT_WITHIN: Duration = Duration::from_secs(5);

pub struct Log {
    path: PathBuf,
    lock: Mutex<()>,
    /// The last error written, and how often it came again since.
    repeat: Mutex<Option<Repeat>>,
}

struct Repeat {
    text: String,
    first: Instant,
    last: Instant,
    more: usize,
    /// A wait for the repeats to stop (to write their count) is under way.
    waited: bool,
}

/// What [`Log::error`] did with an error.
#[derive(Debug, PartialEq, Eq)]
pub enum Logged {
    Written,
    /// Counted as a repeat; the count is written once the repeats stop ([`Log::settle`]).
    Counted,
    /// Counted as the first repeat of the last error: its caller calls [`Log::settle`]
    /// until it says the count is written.
    CountedFirst,
}

impl Log {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), lock: Mutex::new(()), repeat: Mutex::new(None) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Appends an event with the time; `details` follow it, one per line, indented. A log
    /// that cannot be written is let go: it must never stop the work it reports on.
    pub fn event(&self, text: &str, details: &[String]) {
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = std::fs::rename(&self.path, self.path.with_extension("old.log"));
        }
        let mut out = format!("{}  {text}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
        for line in details {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = file.write_all(out.as_bytes());
        }
    }

    /// Appends an error the app showed, unless it is the last one again within
    /// [`REPEAT_WITHIN`]: that is counted, and the count written once they stop.
    pub fn error(&self, text: &str, details: &[String]) -> Logged {
        self.error_at(text, details, Instant::now())
    }

    fn error_at(&self, text: &str, details: &[String], now: Instant) -> Logged {
        let mut repeat = self.repeat.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = repeat.as_mut()
            && r.text == text
            && now.saturating_duration_since(r.last) < REPEAT_WITHIN
        {
            r.more += 1;
            r.last = now;
            return if std::mem::replace(&mut r.waited, true) { Logged::Counted } else { Logged::CountedFirst };
        }
        if let Some(ended) = repeat.take() {
            self.write_count(&ended);
        }
        self.event(text, details);
        *repeat = Some(Repeat { text: text.to_owned(), first: now, last: now, more: 0, waited: false });
        Logged::Written
    }

    /// Writes how often the last error came again, once it has stopped coming. True when
    /// nothing is left to write.
    pub fn settle(&self) -> bool {
        self.settle_at(Instant::now())
    }

    fn settle_at(&self, now: Instant) -> bool {
        let mut repeat = self.repeat.lock().unwrap_or_else(|e| e.into_inner());
        match repeat.as_mut() {
            Some(r) if r.more > 0 && now.saturating_duration_since(r.last) < REPEAT_WITHIN => false,
            Some(r) => {
                self.write_count(r);
                r.more = 0;
                r.waited = false;
                true
            }
            None => true,
        }
    }

    fn write_count(&self, r: &Repeat) {
        if r.more > 0 {
            let secs = r.last.saturating_duration_since(r.first).as_secs().max(1);
            self.event(&format!("{} more time(s) in {secs} s: {}", r.more, r.text), &[]);
        }
    }

    /// Opens the log in the system's viewer for text files (it is made first if empty).
    pub fn open(&self) -> std::io::Result<()> {
        if !self.path.is_file() {
            self.event("Events log started", &[]);
        }
        open_in_system(&self.path)
    }
}

/// Opens a file or folder in the system's viewer for it (a folder in the file manager).
pub fn open_in_system(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let opener = "xdg-open";
    // Under WSL a Linux desktop is rarely set up: Explorer opens it, by its Windows path.
    #[cfg(all(unix, not(target_os = "macos")))]
    if c1model::platform::is_wsl()
        && let Ok(out) = std::process::Command::new("wslpath").arg("-w").arg(path).output()
        && out.status.success()
    {
        let windows = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        return std::process::Command::new("explorer.exe").arg(windows).spawn().map(|_| ());
    }
    // Explorer reports failure even when it opened the file; only starting it counts.
    std::process::Command::new(opener).arg(path).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_append_with_their_details_indented() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::new(dir.path().join("events.log"));
        log.event("one", &[]);
        log.event("two", &["a".into(), "b".into()]);
        let text = std::fs::read_to_string(log.path()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4);
        assert!(lines[0].ends_with("  one"));
        assert!(lines[1].ends_with("  two"));
        assert_eq!(&lines[2..], ["    a", "    b"]);
    }

    fn lines(log: &Log) -> Vec<String> {
        let text = std::fs::read_to_string(log.path()).unwrap_or_default();
        // Past the time, which is "YYYY-MM-DD HH:MM:SS  ".
        text.lines().map(|l| l.get(21..).unwrap_or(l).to_owned()).collect()
    }

    #[test]
    fn an_error_repeated_quickly_is_written_once_then_counted() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::new(dir.path().join("events.log"));
        let t = Instant::now();
        assert_eq!(log.error_at("Error: boom", &[], t), Logged::Written);
        assert_eq!(log.error_at("Error: boom", &[], t + Duration::from_secs(1)), Logged::CountedFirst);
        assert_eq!(log.error_at("Error: boom", &[], t + Duration::from_secs(3)), Logged::Counted);
        assert_eq!(lines(&log), ["Error: boom"]);
        // Still coming: nothing yet.
        assert!(!log.settle_at(t + Duration::from_secs(4)));
        assert!(log.settle_at(t + Duration::from_secs(9)));
        assert_eq!(lines(&log), ["Error: boom", "2 more time(s) in 3 s: Error: boom"]);
        // Long after, it is written again.
        assert_eq!(log.error_at("Error: boom", &[], t + Duration::from_secs(20)), Logged::Written);
        assert_eq!(lines(&log).len(), 3);
    }

    #[test]
    fn another_error_writes_the_count_of_the_last_first() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::new(dir.path().join("events.log"));
        let t = Instant::now();
        log.error_at("one", &[], t);
        log.error_at("one", &[], t);
        assert_eq!(log.error_at("two", &["why".into()], t), Logged::Written);
        assert_eq!(lines(&log), ["one", "1 more time(s) in 1 s: one", "two", "    why"]);
        // Nothing left to count.
        assert!(log.settle_at(t + Duration::from_secs(9)));
        assert_eq!(lines(&log).len(), 4);
    }

    #[test]
    fn a_single_error_leaves_nothing_to_settle() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::new(dir.path().join("events.log"));
        log.error_at("once", &[], Instant::now());
        assert!(log.settle());
        assert_eq!(lines(&log), ["once"]);
    }
}
