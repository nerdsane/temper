//! What a program says it was built from (C-13).
//!
//! No crate here reads a variable while compiling or runs code while the tree builds, so a build knows nothing of its
//! commit. The one way a binary ships, `checks/release-integrity/release.rs`, builds it, and only then writes the commit,
//! the source tree's content hash and the hash of the bytes it built over the blanks in [`STAMP`]. So the bytes a build
//! gives are the same whoever builds them, and blanking the stamp gives them back. A program with blanks left is a
//! development build, which says so, and nothing ships one.

use alloc::format;
use alloc::string::String;

/// A mark the release program finds in the linked bytes, spelled nowhere else in a program, then room for a commit,
/// a tree and a build, each a word of lower-case hex, with a space between.
static STAMP: &[u8] = b"TEMPER-V2-BUILT-FROM:                                                                                                                                                  ";

/// What a release wrote into this program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltFrom {
    pub commit: &'static str,
    /// The git tree of what was built: the hash of the source's content.
    pub content: &'static str,
    /// The SHA-256 of the program as the build left it, with its stamp blank.
    pub build: &'static str,
}

fn is_hex(word: &str) -> bool {
    let lower_hex = |digit: u8| digit.is_ascii_hexdigit() && !digit.is_ascii_uppercase();
    !word.is_empty() && word.bytes().all(lower_hex)
}

/// What this program was built from, if a release wrote it. The compiler knows the stamp's bytes, and they are not
/// what runs, so it must not read them at compile time.
pub fn stamped() -> Option<BuiltFrom> {
    let stamp: &'static [u8] = core::hint::black_box(STAMP);
    let (_, words) = core::str::from_utf8(stamp).ok()?.split_once(':')?;
    let mut words = words.split(' ');
    let (commit, content, build) = (words.next()?, words.next()?, words.next()?);
    let well_formed = is_hex(commit) && is_hex(content) && is_hex(build) && words.next().is_none();
    well_formed.then_some(BuiltFrom { commit, content, build })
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

/// What a release wrote into another program, as its bytes hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StampIn {
    /// A release's stamp, read as [`stamped`] reads this program's.
    Stamped {
        commit: String,
        content: String,
        build: String,
    },
    /// The stamp with its blanks left: a development build.
    Blank,
    /// No stamp, or one no release wrote: no program of ours as a build leaves it.
    NoStamp,
}

/// What a release wrote into the program these bytes are. The mark is taken from this program's own stamp, so no
/// program spells it twice, and the release program finds one stamp in each it ships.
pub fn stamp_in(program: &[u8]) -> StampIn {
    let own: &'static [u8] = core::hint::black_box(STAMP);
    let Some(mark_end) = own.iter().position(|byte| *byte == b':').map(|at| at.saturating_add(1)) else {
        return StampIn::NoStamp;
    };
    let (mark, room) = (
        own.get(..mark_end).unwrap_or_default(),
        own.len().saturating_sub(mark_end),
    );
    let Some(at) = program.windows(mark.len()).position(|window| window == mark) else {
        return StampIn::NoStamp;
    };
    let start = at.saturating_add(mark.len());
    let Some(words) = program.get(start..start.saturating_add(room)) else {
        return StampIn::NoStamp;
    };
    if words.iter().all(|byte| *byte == b' ') {
        return StampIn::Blank;
    }
    let Ok(words) = core::str::from_utf8(words) else {
        return StampIn::NoStamp;
    };
    let mut words = words.split(' ');
    match (words.next(), words.next(), words.next(), words.next()) {
        (Some(commit), Some(content), Some(build), None) if is_hex(commit) && is_hex(content) && is_hex(build) => {
            StampIn::Stamped {
                commit: String::from(commit),
                content: String::from(content),
                build: String::from(build),
            }
        }
        _ => StampIn::NoStamp,
    }
}

/// What a release wrote into this program, as [`stamp_in`] reads another's.
pub fn own_stamp() -> StampIn {
    match stamped() {
        Some(from) => StampIn::Stamped {
            commit: String::from(from.commit),
            content: String::from(from.content),
            build: String::from(from.build),
        },
        None => StampIn::Blank,
    }
}
