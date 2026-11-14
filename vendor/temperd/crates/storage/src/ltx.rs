//! Change files, in the LTX format of `superfly/ltx`, format version 3 (the `LTX1` magic).
//! Every file a pass writes is one that `ltx verify` accepts and `ltx apply` applies,
//! and its bytes equal what the reference encoder writes for the same input.
//!
//! ```text
//! header (100)   LTX1, flags, page size, commit, min TXID, max TXID, timestamp,
//!                pre-apply checksum, WAL fields, node ID, reserved
//! page frames    page number (4), flags (2), compressed size (4), an LZ4 block
//! end of pages   6 zero bytes
//! page index     varints (page, frame offset, frame size) in page order, a zero
//!                varint, then the size of all of those as a big-endian u64
//! trailer (16)   post-apply checksum, file checksum
//! ```
//!
//! How temperd's history maps onto the format:
//!
//! - Each epoch's folder is a separate LTX stream. TXIDs restart at 1 in each one, and
//!   a TXID means nothing outside it. Nothing in a file names its epoch: the object key
//!   does, as in celld. A file holds one TXID, as a Litestream level 0 file does, however
//!   many commits landed between two passes.
//! - A snapshot is what the format calls a snapshot: `MinTXID` is 1, every page is
//!   present and the pre-apply checksum is 0. `e7/13.snapshot` has TXIDs 1 to 13, because
//!   applying it gives what applying 1 to 13 in order gives. A plain file has one TXID,
//!   so `MinTXID` is its TXID, and a plain file at TXID 1 cannot exist.
//! - The commit number is in the pages, in `_temperd_meta`, and the capturer knows it
//!   when it builds a file. The format has no field for it and does not need one.
//! - The WAL fields and node ID stay zero, which the format allows. Nothing reads them,
//!   and SQLite's WAL salts are random, so leaving them out keeps a file's bytes a
//!   function of its pages, TXIDs, checksums and timestamp alone.
//!
//! The rolling checksum of a database is, in effect, the XOR of the CRC of each page
//! with its page number, leaving out SQLite's lock page. See [`PageSums`].
use crate::lz4_block::{Compressor, compress_bound};
use base64::Engine;
use crc::{CRC_64_GO_ISO, Crc};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const PAGE_SIZE: usize = 4096;
const MAGIC: &[u8; 4] = b"LTX1";
const HEADER: usize = 100;
const PAGE_HEADER: usize = 6;
const TRAILER: usize = 16;
/// Says the size field follows the page header and the data is an LZ4 block.
const FRAME_HAS_SIZE: u16 = 1;
/// Set in every checksum the format stores, so that none of them is ever zero.
const CHECKSUM_FLAG: u64 = 1 << 63;
/// `HeaderFlagNoChecksum`: the file gives up the rolling checksums. temperd never does.
const NO_CHECKSUM: u32 = 1 << 1;
/// Holds SQLite's lock bytes at 1 GiB. SQLite never writes it, and LTX leaves it out.
pub const LOCK_PAGE: u32 = (0x4000_0000 / PAGE_SIZE as u32) + 1;
/// Go's `crc64.ISO` table.
const CRC: Crc<u64, crc::Table<16>> = Crc::<u64, crc::Table<16>>::new(&CRC_64_GO_ISO);

/// One change file. `txid` and `min_txid` are the format's `MaxTXID` and `MinTXID`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeFile {
    /// 1 for a snapshot, otherwise `txid`.
    pub min_txid: u64,
    pub txid: u64,
    /// Milliseconds since the Unix epoch, from the clock sample the pass was given.
    pub timestamp_ms: u64,
    /// Database size in pages once this file has been applied.
    pub db_pages: u32,
    /// The database's rolling checksum before this file. 0 on a snapshot.
    pub pre_apply: u64,
    /// The database's rolling checksum after this file.
    pub post_apply: u64,
    pub pages: BTreeMap<u32, Vec<u8>>,
}

impl ChangeFile {
    /// A snapshot holding this database image, as the first file of an actor's history.
    #[must_use]
    pub fn of_image(image: &[u8], timestamp_ms: u64) -> Self {
        let (db_pages, pages) = image_pages(image);
        let mut sums = PageSums::default();
        sums.apply(db_pages, &pages);
        Self {
            min_txid: 1,
            txid: 1,
            timestamp_ms,
            db_pages,
            pre_apply: 0,
            post_apply: sums.rolling(),
            pages,
        }
    }

    /// The format's own test: this file holds every page, and stands on its own.
    #[must_use]
    pub const fn snapshot(&self) -> bool {
        self.min_txid == 1
    }

    /// A pure function of this value: the same value always gives the same bytes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        debug_assert!(self.pages.values().all(|page| page.len() == PAGE_SIZE));
        let mut out = Vec::with_capacity(HEADER + self.pages.len() * 512 + TRAILER);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&(PAGE_SIZE as u32).to_be_bytes());
        out.extend_from_slice(&self.db_pages.to_be_bytes());
        out.extend_from_slice(&self.min_txid.to_be_bytes());
        out.extend_from_slice(&self.txid.to_be_bytes());
        out.extend_from_slice(&self.timestamp_ms.to_be_bytes());
        out.extend_from_slice(&self.pre_apply.to_be_bytes());
        out.resize(HEADER, 0);

        let mut digest = CRC.digest();
        digest.update(&out);
        let mut compressor = Compressor::default();
        let mut index = vec![];
        let mut frame = Vec::with_capacity(PAGE_HEADER + 4 + compress_bound(PAGE_SIZE));
        for (&number, page) in &self.pages {
            let offset = out.len();
            let block = compressor.compress(page);
            frame.clear();
            frame.extend_from_slice(&number.to_be_bytes());
            frame.extend_from_slice(&FRAME_HAS_SIZE.to_be_bytes());
            frame.extend_from_slice(&(block.len() as u32).to_be_bytes());
            // The checksum covers the page itself, not the compressed form of it.
            digest.update(&frame);
            digest.update(page);
            out.extend_from_slice(&frame);
            out.extend_from_slice(&block);
            put_varint(&mut index, u64::from(number));
            put_varint(&mut index, offset as u64);
            put_varint(&mut index, (out.len() - offset) as u64);
        }
        put_varint(&mut index, 0);
        let index_size = (index.len() as u64).to_be_bytes();
        let post_apply = self.post_apply.to_be_bytes();
        for part in [&[0; PAGE_HEADER][..], &index, &index_size, &post_apply] {
            digest.update(part);
            out.extend_from_slice(part);
        }
        out.extend_from_slice(&(CHECKSUM_FLAG | digest.finalize()).to_be_bytes());
        out
    }

    /// Reads a file and checks everything the reference decoder checks. Because each
    /// frame's position is known here, the index must also match it exactly.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < HEADER + PAGE_HEADER + 9 + TRAILER {
            return Err("too short to be an LTX file".into());
        }
        let header = &bytes[..HEADER];
        if &header[..4] != MAGIC {
            return Err("not an LTX file".into());
        }
        let flags = be_u32(header, 4);
        if flags == NO_CHECKSUM {
            return Err("an LTX file with no rolling checksums".into());
        }
        if flags != 0 {
            return Err("an LTX file with unknown flags".into());
        }
        if be_u32(header, 8) as usize != PAGE_SIZE {
            return Err("an LTX file with another page size".into());
        }
        let db_pages = be_u32(header, 12);
        let (min_txid, txid) = (be_u64(header, 16), be_u64(header, 24));
        if min_txid == 0 || min_txid > txid {
            return Err("an LTX file with a bad TXID range".into());
        }
        if min_txid != 1 && min_txid != txid {
            return Err("a file that is neither a snapshot nor one TXID".into());
        }
        let pre_apply = be_u64(header, 40);
        let (wal_offset, wal_size) = (be_u64(header, 48), be_u64(header, 56));
        let salted = be_u32(header, 64) != 0 || be_u32(header, 68) != 0;
        if wal_offset >> 63 != 0 || wal_size >> 63 != 0 {
            return Err("an LTX file with a negative WAL field".into());
        }
        if wal_offset == 0 && (salted || wal_size != 0) {
            return Err("an LTX file with WAL fields but no offset".into());
        }
        let snapshot = min_txid == 1;
        if snapshot && pre_apply != 0 {
            return Err("a snapshot with a pre-apply checksum".into());
        }
        if !snapshot && pre_apply & CHECKSUM_FLAG == 0 {
            return Err("a change file with no pre-apply checksum".into());
        }

        let mut digest = CRC.digest();
        digest.update(header);
        let mut pages = BTreeMap::new();
        let mut frames = vec![];
        let mut at = HEADER;
        let mut previous = 0;
        let mut rolling = CHECKSUM_FLAG;
        loop {
            let head = slice(bytes, at, PAGE_HEADER)?;
            digest.update(head);
            let (number, frame_flags) = (be_u32(head, 0), u16::from_be_bytes([head[4], head[5]]));
            if number == 0 && frame_flags == 0 {
                at += PAGE_HEADER;
                break;
            }
            if number <= previous || number > db_pages || number == LOCK_PAGE {
                return Err(format!("page {number} is out of place"));
            }
            if frame_flags != FRAME_HAS_SIZE {
                return Err(format!("page {number} is not a sized LZ4 block"));
            }
            let size_field = slice(bytes, at + PAGE_HEADER, 4)?;
            digest.update(size_field);
            let size = be_u32(size_field, 0) as usize;
            let block = slice(bytes, at + PAGE_HEADER + 4, size)?;
            let mut page = vec![0; PAGE_SIZE];
            let got = lz4_flex::block::decompress_into(block, &mut page)
                .map_err(|e| format!("page {number}: {e}"))?;
            if got != PAGE_SIZE {
                return Err(format!("page {number} has the wrong length"));
            }
            digest.update(&page);
            rolling = CHECKSUM_FLAG | (rolling ^ page_sum(number, &page));
            let frame_size = PAGE_HEADER + 4 + size;
            frames.push((number, at, frame_size));
            at += frame_size;
            previous = number;
            pages.insert(number, page);
        }

        let index_start = at;
        for &(number, offset, size) in &frames {
            let same = read_varint(bytes, &mut at)? == u64::from(number)
                && read_varint(bytes, &mut at)? == offset as u64
                && read_varint(bytes, &mut at)? == size as u64;
            if !same {
                return Err(format!("the page index disagrees with page {number}"));
            }
        }
        if read_varint(bytes, &mut at)? != 0 {
            return Err("the page index has an extra entry".into());
        }
        let index_size = slice(bytes, at, 8)?;
        if be_u64(index_size, 0) != (at - index_start) as u64 {
            return Err("the page index has the wrong size".into());
        }
        digest.update(&bytes[index_start..at]);
        digest.update(index_size);
        at += 8;
        let trailer = slice(bytes, at, TRAILER)?;
        if at + TRAILER != bytes.len() {
            return Err("bytes after the end of an LTX file".into());
        }
        digest.update(&trailer[..8]);
        let (post_apply, file_checksum) = (be_u64(trailer, 0), be_u64(trailer, 8));
        if file_checksum != CHECKSUM_FLAG | digest.finalize() {
            return Err("file checksum mismatch".into());
        }
        if post_apply & CHECKSUM_FLAG == 0 {
            return Err("a file with no post-apply checksum".into());
        }
        if snapshot {
            // Frames ascend and none is the lock page, so counting them is enough.
            let holds = u64::from(db_pages) - u64::from(db_pages >= LOCK_PAGE);
            if pages.len() as u64 != holds {
                return Err("a snapshot with pages missing".into());
            }
            if rolling != post_apply {
                return Err("a snapshot's pages do not match its post-apply checksum".into());
            }
        }
        Ok(Self {
            min_txid,
            txid,
            timestamp_ms: be_u64(header, 32),
            db_pages,
            pre_apply,
            post_apply,
            pages,
        })
    }
}

/// `ChecksumPage`: the CRC of the page number and the page, with the flag set.
fn page_sum(number: u32, page: &[u8]) -> u64 {
    let mut digest = CRC.digest();
    digest.update(&number.to_be_bytes());
    digest.update(page);
    CHECKSUM_FLAG | digest.finalize()
}

/// The checksum of each page of a database, and so its rolling checksum: what
/// `ltx apply` would compute reading the whole file, without reading the whole file.
/// A page costs 8 bytes of memory here.
///
/// It holds the state of the pages and knows nothing of SQLite's log, so a checkpoint
/// or a log reset leaves it alone. Only a new baseline replaces it: a snapshot pass,
/// or a rebuild starting from a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSums {
    sums: Vec<u64>,
    rolling: u64,
}

impl Default for PageSums {
    fn default() -> Self {
        Self {
            sums: vec![],
            rolling: CHECKSUM_FLAG,
        }
    }
}

impl PageSums {
    #[must_use]
    pub const fn rolling(&self) -> u64 {
        self.rolling
    }
    /// How many pages of the database these sums say it has.
    #[must_use]
    pub fn pages(&self) -> u32 {
        u32::try_from(self.sums.len()).unwrap_or(u32::MAX)
    }
    /// Whether this page holds what these sums say page `number` holds: `None` for the lock page and for a page past
    /// the database's end, which they say nothing of.
    #[must_use]
    pub fn holds(&self, number: u32, page: &[u8]) -> Option<bool> {
        if number == LOCK_PAGE {
            return None;
        }
        let sum = *self.sums.get((number as usize).checked_sub(1)?)?;
        Some(sum == page_sum(number, page))
    }
    /// Change the database's size, then replace these pages. A page added to the size
    /// that is not among them reads as zeros, as it would in the database file.
    pub fn apply(&mut self, db_pages: u32, pages: &BTreeMap<u32, Vec<u8>>) {
        let size = db_pages as usize;
        for sum in self.sums.drain(size.min(self.sums.len())..) {
            self.rolling = CHECKSUM_FLAG | (self.rolling ^ sum);
        }
        let zeros = [0; PAGE_SIZE];
        for number in self.sums.len() as u32 + 1..=db_pages {
            let sum = if number == LOCK_PAGE {
                0
            } else if pages.contains_key(&number) {
                CHECKSUM_FLAG
            } else {
                page_sum(number, &zeros)
            };
            self.sums.push(sum);
            self.rolling = CHECKSUM_FLAG | (self.rolling ^ sum);
        }
        for (&number, page) in pages {
            if number == LOCK_PAGE || number > db_pages {
                continue;
            }
            let sum = page_sum(number, page);
            let slot = &mut self.sums[number as usize - 1];
            self.rolling = CHECKSUM_FLAG | (self.rolling ^ *slot ^ sum);
            *slot = sum;
        }
    }
}

/// Base64 SHA-256, the form S3's checksum header takes.
pub fn checksum(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(bytes))
}

/// Splits a database image into pages for a snapshot, leaving out the lock page.
#[must_use]
pub fn image_pages(image: &[u8]) -> (u32, BTreeMap<u32, Vec<u8>>) {
    let (whole, _) = image.as_chunks::<PAGE_SIZE>();
    let pages = whole
        .iter()
        .zip(1_u32..)
        .filter(|(_, number)| *number != LOCK_PAGE)
        .map(|(page, number)| (number, page.to_vec()))
        .collect();
    (whole.len() as u32, pages)
}

/// The database image from a snapshot and the change files after it, in order. Each
/// file must follow the one before it, must start from the checksum the database has
/// at that point, and must leave the database with the checksum it says it does. Files
/// from another epoch's stream fail here, because their checksums do not follow on.
pub fn rebuild(files: &[ChangeFile]) -> Result<Vec<u8>, String> {
    let first = files.first().ok_or("nothing to rebuild from")?;
    if !first.snapshot() {
        return Err("a rebuild must start from a snapshot".into());
    }
    let mut image = vec![];
    let mut sums = PageSums::default();
    let mut previous = None;
    for f in files {
        if previous.is_some_and(|txid: u64| f.txid != txid + 1) {
            return Err("change files out of sequence".into());
        }
        previous = Some(f.txid);
        if f.snapshot() {
            image.clear();
            sums = PageSums::default();
        } else if f.pre_apply != sums.rolling() {
            return Err(format!(
                "TXID {} starts from another database: pre-apply checksum {:016x}, database {:016x}",
                f.txid,
                f.pre_apply,
                sums.rolling()
            ));
        }
        image.resize(f.db_pages as usize * PAGE_SIZE, 0);
        for (&number, page) in &f.pages {
            let at = (number as usize).saturating_sub(1) * PAGE_SIZE;
            if number == 0 || at + PAGE_SIZE > image.len() {
                return Err("page beyond the end of the database".into());
            }
            image[at..at + PAGE_SIZE].copy_from_slice(page);
        }
        sums.apply(f.db_pages, &f.pages);
        if f.post_apply != sums.rolling() {
            return Err(format!(
                "TXID {} gives another database: post-apply checksum {:016x}, database {:016x}",
                f.txid,
                f.post_apply,
                sums.rolling()
            ));
        }
    }
    Ok(image)
}

fn slice(bytes: &[u8], at: usize, size: usize) -> Result<&[u8], String> {
    at.checked_add(size)
        .and_then(|end| bytes.get(at..end))
        .ok_or_else(|| "an LTX file ended early".into())
}
fn be_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
fn be_u64(bytes: &[u8], at: usize) -> u64 {
    (u64::from(be_u32(bytes, at)) << 32) | u64::from(be_u32(bytes, at + 4))
}
fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}
fn read_varint(bytes: &[u8], at: &mut usize) -> Result<u64, String> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*at).ok_or("an LTX file ended early")?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err("a page index number is too long".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(fill: u8) -> Vec<u8> {
        (0..PAGE_SIZE)
            .map(|i| fill.wrapping_add((i % 13) as u8))
            .collect()
    }
    /// A run of files that follow on from each other, as a capturer would write them.
    fn chain(steps: &[(u32, &[(u32, u8)])]) -> Vec<ChangeFile> {
        let mut sums = PageSums::default();
        let mut out = vec![];
        for (at, (db_pages, pages)) in steps.iter().enumerate() {
            let txid = at as u64 + 1;
            let pages: BTreeMap<u32, Vec<u8>> =
                pages.iter().map(|&(n, fill)| (n, page(fill))).collect();
            let pre_apply = if txid == 1 { 0 } else { sums.rolling() };
            sums.apply(*db_pages, &pages);
            out.push(ChangeFile {
                min_txid: txid,
                txid,
                timestamp_ms: 1_000 + txid,
                db_pages: *db_pages,
                pre_apply,
                post_apply: sums.rolling(),
                pages,
            });
        }
        out
    }
    fn three() -> Vec<ChangeFile> {
        chain(&[(2, &[(1, 1), (2, 1)]), (3, &[(3, 2)]), (1, &[(1, 3)])])
    }
    /// Reseal a file after changing it, so that only the check under test can fail.
    fn resealed(mut f: ChangeFile, change: impl FnOnce(&mut ChangeFile)) -> Vec<u8> {
        change(&mut f);
        f.encode()
    }

    #[test]
    fn every_header_field_is_where_the_format_puts_it() {
        let f = ChangeFile {
            min_txid: 13,
            txid: 13,
            timestamp_ms: 0x0102_0304_0506_0708,
            db_pages: 0x0A0B_0C0D,
            pre_apply: CHECKSUM_FLAG | 0x11,
            post_apply: CHECKSUM_FLAG | 0x22,
            pages: BTreeMap::from([(2, page(1)), (9, page(2))]),
        };
        let bytes = f.encode();
        assert_eq!(&bytes[..4], b"LTX1");
        assert_eq!(be_u32(&bytes, 4), 0, "flags");
        assert_eq!(be_u32(&bytes, 8), 4096);
        assert_eq!(be_u32(&bytes, 12), f.db_pages);
        assert_eq!(be_u64(&bytes, 16), 13);
        assert_eq!(be_u64(&bytes, 24), 13);
        assert_eq!(be_u64(&bytes, 32), f.timestamp_ms);
        assert_eq!(be_u64(&bytes, 40), f.pre_apply);
        assert_eq!(&bytes[48..100], &[0; 52], "WAL fields, node ID, reserved");

        assert_eq!(be_u32(&bytes, 100), 2, "first frame's page");
        assert_eq!(
            u16::from_be_bytes([bytes[104], bytes[105]]),
            1,
            "has a size"
        );
        let first = be_u32(&bytes, 106) as usize;
        let mut decompressed = vec![0; PAGE_SIZE];
        lz4_flex::block::decompress_into(&bytes[110..110 + first], &mut decompressed).unwrap();
        assert_eq!(decompressed, page(1));
        let second_at = 110 + first;
        assert_eq!(be_u32(&bytes, second_at), 9);
        let second = be_u32(&bytes, second_at + 6) as usize;
        let end_at = second_at + 10 + second;
        assert_eq!(&bytes[end_at..end_at + 6], &[0; 6], "end of pages");

        let mut at = end_at + 6;
        for want in [
            2,
            100,
            10 + first as u64,
            9,
            second_at as u64,
            10 + second as u64,
            0,
        ] {
            assert_eq!(read_varint(&bytes, &mut at).unwrap(), want);
        }
        assert_eq!(be_u64(&bytes, at), (at - end_at - 6) as u64, "index size");
        assert_eq!(be_u64(&bytes, at + 8), f.post_apply);
        assert_ne!(be_u64(&bytes, at + 16) & CHECKSUM_FLAG, 0, "file checksum");
        assert_eq!(at + 24, bytes.len());
        assert_eq!(ChangeFile::decode(&bytes).unwrap(), f);
    }

    #[test]
    fn a_file_round_trips_and_tells_what_it_is() {
        for f in three() {
            assert_eq!(ChangeFile::decode(&f.encode()).unwrap(), f);
        }
        let first = &three()[0];
        assert!(first.snapshot());
        assert!(!three()[1].snapshot());
        // A later snapshot: TXIDs 1 to 13, every page, and no checksum before it.
        let (db_pages, pages) = image_pages(&[page(1), page(2)].concat());
        let mut sums = PageSums::default();
        sums.apply(db_pages, &pages);
        let later = ChangeFile {
            min_txid: 1,
            txid: 13,
            timestamp_ms: 5,
            db_pages,
            pre_apply: 0,
            post_apply: sums.rolling(),
            pages,
        };
        let decoded = ChangeFile::decode(&later.encode()).unwrap();
        assert!(decoded.snapshot());
        assert_eq!(decoded, later);
    }

    #[test]
    fn any_changed_byte_is_refused_or_decodes_to_the_same_file() {
        for f in three() {
            let bytes = f.encode();
            let mut refused = 0;
            for at in 0..bytes.len() {
                for bit in [0x01, 0x80] {
                    let mut bad = bytes.clone();
                    bad[at] ^= bit;
                    match ChangeFile::decode(&bad) {
                        Err(_) => refused += 1,
                        // Another valid LZ4 encoding of the same page is the same file.
                        Ok(same) => assert_eq!(same, f, "byte {at} bit {bit}"),
                    }
                }
            }
            assert!(refused > bytes.len(), "{refused} of {}", bytes.len() * 2);
            for cut in [1, 8, 16, 17, bytes.len() / 2, bytes.len() - 1] {
                assert!(ChangeFile::decode(&bytes[..bytes.len() - cut]).is_err());
            }
            let mut longer = bytes.clone();
            longer.push(0);
            assert!(ChangeFile::decode(&longer).is_err(), "bytes after the end");
        }
        assert!(ChangeFile::decode(&[]).is_err());
    }

    #[test]
    fn a_wrong_file_checksum_is_refused() {
        let bytes = three()[1].encode();
        let at = bytes.len() - 8;
        let stored = be_u64(&bytes, at);
        for wrong in [stored ^ 1, stored & !CHECKSUM_FLAG, 0] {
            let mut bad = bytes.clone();
            bad[at..].copy_from_slice(&wrong.to_be_bytes());
            assert_eq!(
                ChangeFile::decode(&bad).unwrap_err(),
                "file checksum mismatch"
            );
        }
    }

    #[test]
    fn a_wrong_rolling_checksum_is_detected_on_restore() {
        let good = three();
        assert_eq!(rebuild(&good).unwrap().len(), PAGE_SIZE);

        // The file's own checksum holds in each of these: it was written by someone
        // who was wrong about the database, not damaged on the way.
        let mut wrong_start = good.clone();
        wrong_start[1].pre_apply ^= 4;
        let again = ChangeFile::decode(&wrong_start[1].encode()).unwrap();
        assert!(
            rebuild(&[good[0].clone(), again])
                .unwrap_err()
                .contains("pre-apply")
        );

        let mut wrong_end = good.clone();
        wrong_end[1].post_apply ^= 4;
        let again = ChangeFile::decode(&wrong_end[1].encode()).unwrap();
        assert!(
            rebuild(&[good[0].clone(), again])
                .unwrap_err()
                .contains("post-apply")
        );

        // A page changed after the checksum was taken.
        let mut changed = good.clone();
        changed[1].pages.get_mut(&3).unwrap()[9] ^= 1;
        let again = ChangeFile::decode(&changed[1].encode()).unwrap();
        assert!(
            rebuild(&[good[0].clone(), again])
                .unwrap_err()
                .contains("post-apply")
        );

        // A snapshot says enough to be checked by itself.
        let bad = resealed(good[0].clone(), |f| f.post_apply ^= 4);
        assert!(ChangeFile::decode(&bad).unwrap_err().contains("post-apply"));
    }

    #[test]
    fn a_file_from_another_stream_does_not_follow_on() {
        let ours = three();
        // Two different pages: see the linearity test below for why they must differ.
        let theirs = chain(&[(2, &[(1, 7), (2, 9)]), (3, &[(3, 8)])]);
        assert!(
            rebuild(&[ours[0].clone(), theirs[1].clone()])
                .unwrap_err()
                .contains("pre-apply")
        );
    }

    // The format XORs CRCs, and a CRC is linear, so two equal pages cancel each other's
    // contents. This is what the rolling checksum cannot see. The file checksum, SQLite's
    // own check and the audit's comparison with the owner are what catch such a change.
    #[test]
    fn the_rolling_checksum_cannot_tell_apart_two_pairs_of_equal_pages() {
        let pair = |fill| chain(&[(2, &[(1, fill), (2, fill)])])[0].post_apply;
        assert_eq!(pair(1), pair(7));
        let two = chain(&[(2, &[(1, 1), (2, 7)])])[0].post_apply;
        assert_ne!(pair(1), two);
    }

    #[test]
    fn compression_is_a_pure_function_of_the_page() {
        let f = &three()[0];
        assert_eq!(f.encode(), f.encode());
        // A compressor's table does not carry over from one page to the next.
        let mut used = Compressor::default();
        let a = page(1);
        let noise: Vec<u8> = (0..PAGE_SIZE as u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        used.compress(&noise);
        assert_eq!(used.compress(&a), Compressor::default().compress(&a));
        // A page that will not compress still fits a block, and round trips.
        let f = ChangeFile {
            min_txid: 2,
            txid: 2,
            timestamp_ms: 0,
            db_pages: 1,
            pre_apply: CHECKSUM_FLAG,
            post_apply: CHECKSUM_FLAG,
            pages: BTreeMap::from([(1, noise)]),
        };
        assert_eq!(ChangeFile::decode(&f.encode()).unwrap(), f);
    }

    #[test]
    fn the_timestamp_is_the_only_input_that_is_not_about_the_database() {
        let f = three()[1].clone();
        let later = ChangeFile {
            timestamp_ms: f.timestamp_ms + 1,
            ..f.clone()
        };
        assert_ne!(f.encode(), later.encode());
        assert_eq!(
            ChangeFile::decode(&later.encode()).unwrap().timestamp_ms,
            later.timestamp_ms
        );
    }

    #[test]
    fn a_rebuild_follows_the_database_size_and_needs_a_snapshot_first() {
        let files = three();
        let image = rebuild(&files).unwrap();
        assert_eq!((image.len(), image[0]), (PAGE_SIZE, 3));
        let image = rebuild(&files[..2]).unwrap();
        assert_eq!((image.len(), image[PAGE_SIZE * 2]), (PAGE_SIZE * 3, 2));
        assert!(rebuild(&files[1..]).is_err());
        assert!(rebuild(&[files[0].clone(), files[2].clone()]).is_err());
    }

    #[test]
    fn rolling_checksums_match_a_whole_file_read_through_size_changes() {
        // `ltx apply` reads every page of the file, zeros included.
        let whole = |image: &[u8]| {
            let (whole, _) = image.as_chunks::<PAGE_SIZE>();
            whole
                .iter()
                .zip(1_u32..)
                .fold(CHECKSUM_FLAG, |rolling, (page, number)| {
                    CHECKSUM_FLAG | (rolling ^ page_sum(number, page))
                })
        };
        let files = chain(&[
            (2, &[(1, 1), (2, 1)]),
            (5, &[(5, 2)]), // Pages 3 and 4 read as zeros.
            (3, &[(1, 4)]),
            (3, &[(3, 5)]),
        ]);
        for n in 1..=files.len() {
            let image = rebuild(&files[..n]).unwrap();
            assert_eq!(files[n - 1].post_apply, whole(&image), "after file {n}");
        }
    }

    #[test]
    fn the_lock_page_is_left_out_everywhere() {
        assert_eq!(LOCK_PAGE, 262_145);
        let mut sums = PageSums::default();
        sums.apply(0, &BTreeMap::new());
        assert_eq!(sums.rolling(), CHECKSUM_FLAG, "an empty database");

        // Growing past the lock page counts it for nothing, written or not. The pages
        // below it are given, so that this does not checksum a gigabyte of zeros.
        let below: BTreeMap<u32, Vec<u8>> = (1..LOCK_PAGE).map(|n| (n, vec![])).collect();
        let (mut with, mut without) = (PageSums::default(), PageSums::default());
        with.apply(LOCK_PAGE, &below);
        without.apply(LOCK_PAGE - 1, &below);
        assert_eq!(with.rolling(), without.rolling());
        let lock = BTreeMap::from([(LOCK_PAGE, page(1))]);
        with.apply(LOCK_PAGE, &lock);
        assert_eq!(with.rolling(), without.rolling());

        // A frame for the lock page is refused, and so is a snapshot without its pages.
        let bad = ChangeFile {
            min_txid: 2,
            txid: 2,
            timestamp_ms: 0,
            db_pages: LOCK_PAGE,
            pre_apply: CHECKSUM_FLAG,
            post_apply: CHECKSUM_FLAG,
            pages: lock,
        };
        assert!(
            ChangeFile::decode(&bad.encode())
                .unwrap_err()
                .contains("out of place")
        );
    }

    // A gigabyte of memory, so not in the default run. `temperd-dst lock-page-file` writes
    // the same file for `scripts/ltx_reference.py` to give to the reference tool.
    #[test]
    #[ignore = "needs 2 GiB of memory; run in release mode"]
    fn a_snapshot_past_the_lock_page_leaves_that_page_out() {
        let image = vec![0; (LOCK_PAGE as usize + 1) * PAGE_SIZE];
        let (db_pages, pages) = image_pages(&image);
        assert_eq!(db_pages, LOCK_PAGE + 1);
        assert_eq!(pages.len(), LOCK_PAGE as usize);
        assert!(!pages.contains_key(&LOCK_PAGE) && pages.contains_key(&(LOCK_PAGE + 1)));
        let mut sums = PageSums::default();
        sums.apply(db_pages, &pages);
        let f = ChangeFile {
            min_txid: 1,
            txid: 1,
            timestamp_ms: 0,
            db_pages,
            pre_apply: 0,
            post_apply: sums.rolling(),
            pages,
        };
        let bytes = f.encode();
        assert_eq!(ChangeFile::decode(&bytes).unwrap(), f);
        assert_eq!(rebuild(&[f]).unwrap(), image);
    }

    #[test]
    fn the_format_rules_of_the_reference_decoder_are_enforced() {
        let plain = three()[1].clone();
        let refused = |f: ChangeFile, why: &str| {
            let error = ChangeFile::decode(&f.encode()).unwrap_err();
            assert!(error.contains(why), "{error}");
        };
        refused(
            ChangeFile {
                min_txid: 0,
                ..plain.clone()
            },
            "TXID range",
        );
        refused(
            ChangeFile {
                min_txid: 3,
                ..plain.clone()
            },
            "TXID range",
        );
        refused(
            ChangeFile {
                pre_apply: 0,
                ..plain.clone()
            },
            "pre-apply",
        );
        refused(
            ChangeFile {
                pre_apply: 7,
                ..plain.clone()
            },
            "pre-apply",
        );
        refused(
            ChangeFile {
                post_apply: 7,
                ..plain.clone()
            },
            "post-apply",
        );
        refused(
            ChangeFile {
                db_pages: 2,
                ..plain.clone()
            },
            "out of place",
        );
        let snapshot = three()[0].clone();
        refused(
            ChangeFile {
                pre_apply: CHECKSUM_FLAG,
                ..snapshot.clone()
            },
            "pre-apply",
        );
        refused(
            ChangeFile {
                db_pages: 3,
                ..snapshot
            },
            "missing",
        );
    }
}
