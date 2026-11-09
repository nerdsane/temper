//! What a program says it was built from (C-13).
//!
//! No crate here reads a variable while compiling or runs code while the tree builds, so a build knows nothing of its
//! commit. The one way a binary ships, `checks/release-integrity/release.rs`, builds it, and only then writes the commit,
//! the source tree's content hash and the hash of the bytes it built over the blanks in [`STAMP`]. So the bytes a build
//! gives are the same whoever builds them, and blanking the stamp gives them back. A program with blanks left is a
//! development build, which says so, and nothing ships one.

use alloc::format;
use alloc::string::String;

/// How many bytes the stamp's mark takes.
const MARK_BYTES: usize = 21;
/// A mark the release program finds in the linked bytes, spelled nowhere else in a program, then room for a commit,
/// a tree and a build, each a word of lower-case hex, with a space between.
static STAMP: [u8; 167] = *b"TEMPER-V2-BUILT-FROM:                                                                                                                                                  ";

/// A commit and a tree are git's hashes, and a build is a SHA-256.
const COMMIT_DIGITS: usize = 40;
const BUILD_DIGITS: usize = 64;

/// What a release wrote into this program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltFrom {
    pub commit: &'static str,
    /// The git tree of what was built: the hash of the source's content.
    pub content: &'static str,
    /// The SHA-256 of the program as the build left it, with its stamp blank.
    pub build: &'static str,
}

fn is_hex(word: &str, digits: usize) -> bool {
    word.len() == digits
        && word
            .bytes()
            .all(|digit| digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit))
}

/// What this program was built from, if a release wrote it. The compiler knows the stamp's bytes, and they are not
/// what runs, so it must not read them at compile time.
pub fn stamped() -> Option<BuiltFrom> {
    let stamp: &'static [u8; 167] = core::hint::black_box(&STAMP);
    let mut words = core::str::from_utf8(stamp.get(MARK_BYTES..)?).ok()?.split(' ');
    let (commit, content, build) = (words.next()?, words.next()?, words.next()?);
    let well_formed = is_hex(commit, COMMIT_DIGITS) && is_hex(content, COMMIT_DIGITS) && is_hex(build, BUILD_DIGITS);
    (well_formed && words.next().is_none()).then_some(BuiltFrom { commit, content, build })
}

/// How a program says it, in one line.
pub fn said() -> String {
    match stamped() {
        Some(from) => format!(
            "built from commit {}, content {}, build {}",
            from.commit, from.content, from.build
        ),
        None => String::from("not built by a release, so this is a development build"),
    }
}
