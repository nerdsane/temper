//! Files written by the reference LTX implementation, `superfly/ltx` v0.5.3. Nothing in
//! this repository wrote them: `scripts/ltx_vectors` generates them, and the bytes are
//! committed, so these run without Go. They hold storage's reader and writer, and the
//! audit's own reader, to what the reference says.
use serde::Deserialize;
use sha2::{Digest, Sha256};
use temperd_dst::replay::{apply, read_header};
use temperd_storage::ltx::{ChangeFile, PAGE_SIZE, rebuild};

#[derive(Deserialize, Debug)]
struct Vector {
    name: String,
    min_txid: u64,
    max_txid: u64,
    timestamp_ms: u64,
    commit: u32,
    pre_apply: String,
    post_apply: String,
    file_checksum: String,
    pages: Vec<u32>,
    page_sha256: Vec<String>,
    image_sha256: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn sum(number: u64) -> String {
    format!("{number:016x}")
}
fn manifest() -> Vec<Vector> {
    serde_json::from_slice(include_bytes!("vectors/manifest.json")).unwrap()
}
fn bytes(name: &str) -> &'static [u8] {
    match name {
        "chain-1.ltx" => include_bytes!("vectors/chain-1.ltx"),
        "chain-2.ltx" => include_bytes!("vectors/chain-2.ltx"),
        "chain-3.ltx" => include_bytes!("vectors/chain-3.ltx"),
        "chain-4.ltx" => include_bytes!("vectors/chain-4.ltx"),
        "chain-5.ltx" => include_bytes!("vectors/chain-5.ltx"),
        "real.ltx" => include_bytes!("vectors/real.ltx"),
        other => panic!("no vector {other}"),
    }
}
fn decoded(name: &str) -> ChangeFile {
    ChangeFile::decode(bytes(name)).unwrap()
}

#[test]
fn every_field_reads_as_the_reference_wrote_it() {
    let vectors = manifest();
    assert_eq!(vectors.len(), 6);
    for v in vectors {
        let f = decoded(&v.name);
        assert_eq!(f.min_txid, v.min_txid, "{}", v.name);
        assert_eq!(f.txid, v.max_txid, "{}", v.name);
        assert_eq!(f.timestamp_ms, v.timestamp_ms, "{}", v.name);
        assert_eq!(f.db_pages, v.commit, "{}", v.name);
        assert_eq!(sum(f.pre_apply), v.pre_apply, "{}", v.name);
        assert_eq!(sum(f.post_apply), v.post_apply, "{}", v.name);
        assert_eq!(f.pages.keys().copied().collect::<Vec<_>>(), v.pages);
        for (page, want) in f.pages.values().zip(&v.page_sha256) {
            assert_eq!(page.len(), PAGE_SIZE);
            assert_eq!(&hex(&Sha256::digest(page)), want, "{}", v.name);
        }
        let all = bytes(&v.name);
        assert_eq!(hex(&all[all.len() - 8..]), v.file_checksum, "{}", v.name);
        assert_eq!(f.snapshot(), v.min_txid == 1, "{}", v.name);
    }
}

// The writer is a port of the reference's compressor, so the match is exact, including
// the page that will not compress and the block longer than its page.
#[test]
fn writing_what_the_reference_wrote_gives_its_exact_bytes() {
    for v in manifest() {
        let again = decoded(&v.name).encode();
        assert_eq!(hex(&again), hex(bytes(&v.name)), "{}", v.name);
    }
}

#[test]
fn storage_and_the_audit_each_rebuild_what_the_reference_says() {
    let vectors = manifest();
    let image_hash = |name: &str| {
        let v = vectors.iter().find(|v| v.name == name).unwrap();
        v.image_sha256.clone()
    };
    for (name, run) in [
        ("chain-1.ltx", &["chain-1.ltx"][..]),
        ("chain-2.ltx", &["chain-1.ltx", "chain-2.ltx"]),
        (
            "chain-3.ltx",
            &["chain-1.ltx", "chain-2.ltx", "chain-3.ltx"],
        ),
        // The later snapshot stands by itself, and the same run through it agrees.
        ("chain-4.ltx", &["chain-4.ltx"]),
        (
            "chain-4.ltx",
            &["chain-1.ltx", "chain-2.ltx", "chain-3.ltx", "chain-4.ltx"],
        ),
        ("chain-5.ltx", &["chain-4.ltx", "chain-5.ltx"]),
        ("real.ltx", &["real.ltx"]),
    ] {
        let files: Vec<_> = run.iter().map(|n| decoded(n)).collect();
        let storage = rebuild(&files).unwrap();
        assert_eq!(hex(&Sha256::digest(&storage)), image_hash(name), "{run:?}");
        let audit = apply(run.iter().map(|n| bytes(n))).unwrap();
        assert_eq!(audit, storage, "{run:?}");
    }
}

#[test]
fn the_audit_reads_a_snapshots_range_from_the_header() {
    let later = read_header(bytes("chain-4.ltx")).unwrap();
    assert_eq!((later.txid, later.snapshot), (4, true));
    let plain = read_header(bytes("chain-5.ltx")).unwrap();
    assert_eq!((plain.txid, plain.snapshot), (5, false));
}

#[test]
fn a_real_sqlite_database_arrives_whole() {
    let image = rebuild(&[decoded("real.ltx")]).unwrap();
    assert_eq!(image, include_bytes!("vectors/real.sqlite"));
}

// Valid LTX, but not something temperd writes or can restore.
#[test]
fn files_the_format_allows_and_temperd_has_no_use_for_are_refused() {
    for (file, why) in [
        (
            &include_bytes!("vectors/refused-page-size.ltx")[..],
            "another page size",
        ),
        (
            &include_bytes!("vectors/refused-no-checksum.ltx")[..],
            "no rolling checksums",
        ),
        (
            &include_bytes!("vectors/refused-range.ltx")[..],
            "neither a snapshot nor one TXID",
        ),
    ] {
        let error = ChangeFile::decode(file).unwrap_err();
        assert!(error.contains(why), "{error}");
        assert!(apply(std::iter::once(file)).is_err(), "{why}");
    }
}

#[test]
fn a_damaged_file_is_refused_by_both_readers() {
    let original = bytes("chain-2.ltx");
    let good = decoded("chain-2.ltx");
    for at in 0..original.len() {
        let mut bad = original.to_vec();
        bad[at] ^= 0x10;
        match ChangeFile::decode(&bad) {
            Err(_) => assert!(apply_alone(&bad).is_err(), "only storage refused byte {at}"),
            // Another LZ4 encoding of the same page is the same file.
            Ok(same) => assert_eq!(same, good, "byte {at}"),
        }
    }
    for cut in [1, 8, 16, 24, original.len() / 2] {
        let short = &original[..original.len() - cut];
        assert!(ChangeFile::decode(short).is_err(), "cut {cut}");
        assert!(apply_alone(short).is_err(), "cut {cut}");
    }
}
/// Apply a file after what comes before it, so that only this file can fail.
// The format checksums pages after decompression. Some compressed bytes do not matter
// to the result, such as a match's offset inside a run of equal bytes, so damage to one
// of those passes every check, here and in the reference, and leaves the same pages.
#[test]
fn a_flipped_byte_is_refused_or_changes_no_page() {
    const HEADER: usize = 100;
    let file = bytes("chain-1.ltx");
    let (whole, image) = (decoded("chain-1.ltx"), apply_alone(file).unwrap());
    let (mut refused, mut harmless) = (0, 0);
    // Every byte of the header, and every third one after it, to keep this test short.
    for at in (0..HEADER).chain((HEADER..file.len()).step_by(3)) {
        let mut flipped = file.to_vec();
        flipped[at] ^= 1;
        match ChangeFile::decode(&flipped) {
            Ok(f) => {
                harmless += 1;
                assert_eq!(f, whole, "byte {at}");
                assert!(at >= HEADER, "byte {at} of the header passed");
            }
            Err(_) => refused += 1,
        }
        if let Ok(rebuilt) = apply_alone(&flipped) {
            assert_eq!(rebuilt, image, "byte {at}");
        }
    }
    println!("{refused} flips refused, {harmless} changed no page");
    assert!(refused > harmless);
}

fn apply_alone(file: &[u8]) -> Result<Vec<u8>, String> {
    apply([bytes("chain-1.ltx"), file].into_iter())
}

#[test]
fn a_wrong_file_checksum_is_refused_by_both_readers() {
    let original = bytes("chain-2.ltx");
    let mut bad = original.to_vec();
    let last = bad.len() - 1;
    bad[last] ^= 1;
    assert_eq!(
        ChangeFile::decode(&bad).unwrap_err(),
        "file checksum mismatch"
    );
    assert!(apply_alone(&bad).unwrap_err().contains("file checksum"));
}

type Change = fn(&mut ChangeFile);

// Each of these is a well-formed file with a good file checksum, from a writer who had
// the database wrong. Only following the rolling checksums shows it.
#[test]
fn a_wrong_rolling_checksum_is_refused_by_both_readers() {
    let first = decoded("chain-1.ltx");
    let second = decoded("chain-2.ltx");
    let cases: [(&str, Change); 3] = [
        ("pre-apply", |f| f.pre_apply ^= 1 << 20),
        ("post-apply", |f| f.post_apply ^= 1 << 20),
        ("post-apply", |f| {
            f.pages.first_entry().unwrap().get_mut()[100] ^= 1;
        }),
    ];
    for (why, change) in cases {
        let mut wrong = second.clone();
        change(&mut wrong);
        let reread = ChangeFile::decode(&wrong.encode()).unwrap();
        let error = rebuild(&[first.clone(), reread]).unwrap_err();
        assert!(error.contains(why), "{error}");
        assert!(apply_alone(&wrong.encode()).is_err(), "{why}");
    }
    // A run that leaves a file out does not follow on either.
    assert!(apply([bytes("chain-1.ltx"), bytes("chain-3.ltx")].into_iter()).is_err());
}

#[test]
fn compressing_the_same_input_twice_gives_the_same_bytes() {
    for v in manifest() {
        let f = decoded(&v.name);
        assert_eq!(f.encode(), f.encode(), "{}", v.name);
        // Writing something else first changes nothing.
        let other = decoded("chain-3.ltx").encode();
        assert_ne!(other.len(), 0);
        assert_eq!(hex(&f.encode()), hex(bytes(&v.name)), "{}", v.name);
    }
}
