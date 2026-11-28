use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BundleFile {
    pub path: String,
    pub text: String,
}

/// Where a version's bundle holds the files of the version it replaces, which are admission's evidence and no part of it.
pub const REPLACED: &str = "parent/";

pub fn of_the_replaced(path: &str) -> Option<&str> {
    path.strip_prefix(REPLACED)
}

/// A bundle as given, split into the bundle itself and the files of the version it replaces, in the one bundle form.
pub struct Split {
    pub bundle: Vec<u8>,
    pub replaced: Option<Vec<u8>>,
}

/// These bytes split: the bundle is what admission judges and keys its verdict by, and what a node serves, so a bundle
/// given with its parent's files under `parent/` is the same bundle as one given without them. Each side is in the one
/// bundle form of its files, so a bundle of one file is that file's text however it was posted. Bytes that are not a
/// bundle of files are the bundle alone, unchanged.
pub fn split(input: &[u8]) -> Split {
    let alone = || Split {
        bundle: input.to_vec(),
        replaced: None,
    };
    let Ok(mut rest) = core::str::from_utf8(input) else {
        return alone();
    };
    let (mut bundle, mut replaced) = (Vec::new(), Vec::new());
    while !rest.is_empty() {
        let Some((file, after)) = one_file(rest) else {
            return alone();
        };
        match of_the_replaced(&file.path).map(str::to_string) {
            Some(path) => replaced.push(BundleFile { path, ..file }),
            None => bundle.push(file),
        }
        rest = after;
    }
    Split {
        bundle: in_the_order_given(&bundle),
        replaced: (!replaced.is_empty()).then(|| in_the_order_given(&replaced)),
    }
}

/// The first file of a bundle's text, and the text after it. Its length is written as the one form gives it, in decimal
/// with no sign and no leading zero, so a bundle framed again is the bytes it was read from.
pub fn one_file(text: &str) -> Option<(BundleFile, &str)> {
    let (heading, after) = text.split_once('\n')?;
    let (length, path) = heading.split_once(' ')?;
    let count: usize = length.parse().ok()?;
    let body = after.get(..count).filter(|_| count.to_string() == length)?;
    let rest = after.get(body.len()..)?.strip_prefix('\n')?;
    let file = BundleFile {
        path: path.to_string(),
        text: body.to_string(),
    };
    Some((file, rest))
}

pub fn bundle_of_files(files: &[BundleFile]) -> Vec<u8> {
    let mut sorted = files.to_vec();
    sorted.sort_by(|one, other| one.path.cmp(&other.path));
    in_the_order_given(&sorted)
}

/// Files in the one bundle form, in the order given: one file is its text, and more are each framed. A replaced
/// version's files under `parent/` keep the order it was proposed in, since a node hashed that version as it was posted:
/// sorted, a version proposed out of path order could never be replaced (27 Nov 2026: Arni Ops V2's 18b44d65, its
/// `parent` file first, as tools/first-run/evolve.sh writes). One file is its text on both sides, so a version of one
/// file posted framed hashes as one posted as its text, and either can be replaced once this release hashed it (28 Nov
/// 2026). One file's form is its text alone, so the path it was framed under is not kept.
fn in_the_order_given(files: &[BundleFile]) -> Vec<u8> {
    if let [one] = files {
        return one.text.as_bytes().to_vec();
    }
    let mut bytes = Vec::new();
    for file in files {
        bytes.extend_from_slice(format!("{} {}\n", file.text.len(), file.path).as_bytes());
        bytes.extend_from_slice(file.text.as_bytes());
        bytes.push(b'\n');
    }
    bytes
}
