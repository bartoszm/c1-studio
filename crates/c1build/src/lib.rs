//! For build scripts: the version a binary reports, from git.
//!
//! [`emit_version`] sets `C1_VERSION` and `C1_COMMIT` for the crate being built, read
//! with `env!`. The version is `git describe` of the `v*` tags without the `v`: `0.13.0`
//! on a tag, `0.13.0-5-gabc1234` five commits after it. Without git (a copy without
//! `.git`, a source archive) it is the package's own version, and the commit is empty.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Sets `C1_VERSION` and `C1_COMMIT` for the crate whose build script calls it, and has
/// the script run again when HEAD moves (a commit, another branch) or a tag is made.
pub fn emit_version() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("run from a build script"));
    let cargo = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let describe = git(&dir, &["describe", "--tags", "--match", "v[0-9]*", "--abbrev=7"]);
    let commit = git(&dir, &["rev-parse", "--short=7", "HEAD"]).unwrap_or_default();
    println!("cargo:rustc-env=C1_VERSION={}", version(describe.as_deref(), &cargo));
    println!("cargo:rustc-env=C1_COMMIT={commit}");

    println!("cargo:rerun-if-changed=build.rs");
    // HEAD's reflog takes every commit, checkout and reset, also of a branch whose ref is
    // only in packed-refs (after `git gc`), where no loose ref file would be there to watch.
    let mut watched = ["HEAD", "logs/HEAD", "packed-refs", "refs/tags"].map(str::to_owned).to_vec();
    if let Some(branch) = git(&dir, &["symbolic-ref", "-q", "HEAD"]) {
        watched.push(branch);
    }
    for name in watched {
        // Through git: in a worktree HEAD is the worktree's, the refs the repository's.
        let Some(path) = git(&dir, &["rev-parse", "--git-path", &name]) else { continue };
        let path = dir.join(path);
        // A path that is not there would make cargo run the script on every build.
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

/// The version from `git describe`'s output, or the package's version without one.
fn version(describe: Option<&str>, cargo: &str) -> String {
    match describe {
        Some(d) => d.strip_prefix('v').unwrap_or(d).to_owned(),
        None => cargo.to_owned(),
    }
}

/// What a git command prints, trimmed; `None` when git is missing or the command fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).current_dir(dir).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_gives_its_version_and_later_commits_say_how_far_past_it() {
        assert_eq!(version(Some("v0.13.0"), "0.13.0"), "0.13.0");
        assert_eq!(version(Some("v0.13.0-5-gabc1234"), "0.13.0"), "0.13.0-5-gabc1234");
    }

    #[test]
    fn without_git_the_package_version_stands() {
        assert_eq!(version(None, "0.13.0"), "0.13.0");
    }
}
