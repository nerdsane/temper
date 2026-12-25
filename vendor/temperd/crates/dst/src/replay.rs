//! The harness's own reading of the bucket: object keys, change files, and what a run
//! of files rebuilds to. It shares no code with `temperd-storage`, including its LZ4 and
//! CRC-64 libraries, so a bug in how storage names, writes or chooses files cannot hide
//! itself from the audit. It reads LTX from the format's specification, and it is
//! stricter than a general reader, because it knows exactly what temperd may write.
//!
//! The test actor also lives here, because the audit has to read what it wrote.
use rusqlite::{Connection, MAIN_DB, OptionalExtension};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use temperd_storage::db::Txn;
use temperd_storage::failure::Failure;

type Result<T> = std::result::Result<T, String>;
/// What a call on a transaction ends in.
type InTxn<T> = std::result::Result<T, Failure>;
/// One row of an image: its key and its value.
type Row = (Vec<u8>, Vec<u8>);

const PAGE: usize = 4096;
const MAGIC: &[u8] = b"LTX1";
/// Set in every checksum LTX stores.
const FLAG: u64 = 1 << 63;
/// The page holding SQLite's lock bytes at 1 GiB, which LTX leaves out.
const LOCK_PAGE: usize = (1 << 30) / PAGE + 1;
/// A write's second row, large enough that its transaction spans several pages.
const BLOB_BYTES: usize = 5_000;
/// A row larger than the page cache, so that SQLite writes pages to the log before commit.
const SPILL_BYTES: usize = 512 << 10;

fn log_key(position: usize) -> Vec<u8> {
    format!("log/{position:016}").into_bytes()
}
/// A firing of this setting got as far as doing its work.
#[must_use]
pub fn fired_key(setting: u64) -> Vec<u8> {
    format!("timer/fired/{setting:016}").into_bytes()
}
/// A failing firing of this setting wrote this, and its rollback must undo it.
#[must_use]
pub fn undone_key(setting: u64) -> Vec<u8> {
    format!("timer/undone/{setting:016}").into_bytes()
}
/// This setting was cancelled or replaced.
#[must_use]
pub fn ended_key(setting: u64) -> Vec<u8> {
    format!("timer/ended/{setting:016}").into_bytes()
}
fn blob_key(id: u64) -> Vec<u8> {
    format!("blob/{id:016}").into_bytes()
}
/// The test actor's row in the log, if this row is one. Another type's rows can sit under the same
/// prefix, and they have other shapes.
fn log_row(key: &[u8], value: &[u8]) -> Option<u64> {
    let position = std::str::from_utf8(key.strip_prefix(b"log/")?).ok()?;
    if position.len() != 16 || !position.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(u64::from_be_bytes(value.try_into().ok()?))
}

/// One call on the test actor. A write adds its ID to the log and a large row beside
/// it, in one transaction. Both kinds return the log as they saw it.
pub fn run_call(txn: &mut Txn<'_>, id: u64, write: bool) -> InTxn<Vec<u64>> {
    let mut log = read_log(txn)?;
    if write {
        txn.put(&blob_key(id), &vec![id.to_le_bytes()[0]; BLOB_BYTES])?;
        txn.put(&log_key(log.len()), &id.to_be_bytes())?;
        log.push(id);
    }
    Ok(log)
}
/// A write's large row alone.
pub fn write_blob(txn: &mut Txn<'_>, id: u64, bytes: usize) -> InTxn<()> {
    txn.put(&blob_key(id), &vec![id.to_le_bytes()[0]; bytes])
}
/// A write's log row alone. Returns the log as it now stands.
pub fn write_log(txn: &mut Txn<'_>, id: u64) -> InTxn<Vec<u64>> {
    let mut log = read_log(txn)?;
    txn.put(&log_key(log.len()), &id.to_be_bytes())?;
    log.push(id);
    Ok(log)
}
/// The test actor's log, as a handler sees it.
pub fn read_log(txn: &mut Txn<'_>) -> InTxn<Vec<u64>> {
    Ok(txn
        .list(b"log/")?
        .iter()
        .filter_map(|(key, value)| log_row(key, value))
        .collect())
}

/// The write's second row, early and far larger than the page cache. SQLite spills
/// uncommitted pages into the log, where the capturer must not copy them.
pub fn spill(txn: &mut Txn<'_>, id: u64) -> InTxn<()> {
    txn.put(&blob_key(id), &vec![id.to_le_bytes()[0]; SPILL_BYTES])
}
/// Both of the test actor's tables, as a handler sees them.
pub fn read_state(txn: &mut Txn<'_>) -> InTxn<ActorState> {
    let blobs = txn.list(b"blob/")?;
    let ids = blobs.iter().filter_map(|(key, _)| {
        let id = key
            .strip_prefix(b"blob/")
            .and_then(|id| std::str::from_utf8(id).ok());
        id.and_then(digits)
    });
    Ok(ActorState {
        log: read_log(txn)?,
        blobs: ids.collect(),
        rows: hash_rows(txn.list(b"")?.iter()),
    })
}

/// An object's key, read without any help from `temperd-storage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileKey {
    /// The key's text before its epoch folder.
    pub actor_prefix: String,
    pub epoch: u64,
    pub txid: u64,
    pub snapshot: bool,
}
fn digits(text: &str) -> Option<u64> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}
#[must_use]
pub fn parse_file_key(key: &str) -> Option<FileKey> {
    let (folder, file) = key.rsplit_once('/')?;
    let (actor_prefix, epoch) = folder.rsplit_once("/e")?;
    let (txid, snapshot) = match file.strip_suffix(".snapshot") {
        Some(txid) => (txid, true),
        None => (file, false),
    };
    Some(FileKey {
        actor_prefix: actor_prefix.to_owned(),
        epoch: digits(epoch)?,
        txid: digits(txid)?,
        snapshot,
    })
}

/// A change file's fields, read by this file's own parser.
#[derive(Debug)]
struct File {
    snapshot: bool,
    db_pages: usize,
    pre_apply: u64,
    post_apply: u64,
    /// Page number, page, and the page's checksum.
    pages: Vec<(usize, Vec<u8>, u64)>,
}
fn be_u32(bytes: &[u8], at: usize) -> Result<usize> {
    let raw: [u8; 4] = bytes
        .get(at..at + 4)
        .and_then(|b| b.try_into().ok())
        .ok_or("a change file ended early")?;
    Ok(u32::from_be_bytes(raw) as usize)
}
fn be_u64(bytes: &[u8], at: usize) -> Result<u64> {
    let raw: [u8; 8] = bytes
        .get(at..at + 8)
        .and_then(|b| b.try_into().ok())
        .ok_or("a change file ended early")?;
    Ok(u64::from_be_bytes(raw))
}
/// What a change file says about itself. LTX has no room for an epoch or a commit
/// number. The key gives the epoch, and the commit number is in the pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub txid: u64,
    pub snapshot: bool,
}
pub fn read_header(bytes: &[u8]) -> Result<Header> {
    if bytes.get(..4) != Some(MAGIC) {
        return Err("not an LTX file".into());
    }
    Ok(Header {
        txid: be_u64(bytes, 24)?,
        snapshot: be_u64(bytes, 16)? == 1,
    })
}

const POLYNOMIAL: u64 = 0xD800_0000_0000_0000;
/// Tables for taking 8 bytes at a time, because the audit reads every file many times.
const TABLES: [[u64; 256]; 8] = {
    let mut tables = [[0; 256]; 8];
    let mut byte = 0;
    while byte < 256 {
        let mut crc = byte as u64;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ POLYNOMIAL
            } else {
                crc >> 1
            };
            bit += 1;
        }
        tables[0][byte] = crc;
        byte += 1;
    }
    let mut byte = 0;
    while byte < 256 {
        let mut table = 1;
        while table < 8 {
            let previous = tables[table - 1][byte];
            tables[table][byte] = (previous >> 8) ^ tables[0][(previous & 0xff) as usize];
            table += 1;
        }
        byte += 1;
    }
    tables
};
/// The CRC-64 of Go's `crc64.ISO`, one running value at a time.
fn crc(mut state: u64, bytes: &[u8]) -> u64 {
    state = !state;
    let (words, rest) = bytes.as_chunks::<8>();
    for word in words {
        let x = state ^ u64::from_le_bytes(*word);
        state = TABLES[7][(x & 0xff) as usize]
            ^ TABLES[6][((x >> 8) & 0xff) as usize]
            ^ TABLES[5][((x >> 16) & 0xff) as usize]
            ^ TABLES[4][((x >> 24) & 0xff) as usize]
            ^ TABLES[3][((x >> 32) & 0xff) as usize]
            ^ TABLES[2][((x >> 40) & 0xff) as usize]
            ^ TABLES[1][((x >> 48) & 0xff) as usize]
            ^ TABLES[0][(x >> 56) as usize];
    }
    for byte in rest {
        state = TABLES[0][((state ^ u64::from(*byte)) & 0xff) as usize] ^ (state >> 8);
    }
    !state
}
fn page_checksum(number: usize, page: &[u8]) -> u64 {
    let state = crc(0, &(number as u32).to_be_bytes());
    FLAG | crc(state, page)
}

/// One LZ4 block, which must expand to exactly one page.
fn expand(block: &[u8]) -> Result<Vec<u8>> {
    let bad = "a page is not a valid LZ4 block";
    let length = |at: &mut usize, mut total: usize| -> Result<usize> {
        if total == 15 {
            loop {
                let more = *block.get(*at).ok_or(bad)?;
                *at += 1;
                total += usize::from(more);
                if more != 255 {
                    break;
                }
            }
        }
        Ok(total)
    };
    let mut page = Vec::with_capacity(PAGE);
    let mut at = 0;
    loop {
        let token = *block.get(at).ok_or(bad)?;
        at += 1;
        let literals = length(&mut at, usize::from(token >> 4))?;
        page.extend_from_slice(block.get(at..at + literals).ok_or(bad)?);
        at += literals;
        if at == block.len() {
            break;
        }
        let distance = block.get(at..at + 2).ok_or(bad)?;
        let distance = usize::from(u16::from_le_bytes([distance[0], distance[1]]));
        at += 2;
        let copies = length(&mut at, usize::from(token & 15))? + 4;
        let from = page.len().checked_sub(distance).filter(|_| distance > 0);
        let from = from.ok_or(bad)?;
        if page.len() + copies > PAGE {
            return Err(bad.into());
        }
        // A match may overlap what it is writing, so this goes a byte at a time.
        for i in from..from + copies {
            page.push(page[i]);
        }
    }
    if page.len() != PAGE {
        return Err(bad.into());
    }
    Ok(page)
}
fn read_varint(bytes: &[u8], at: &mut usize) -> Result<u64> {
    let mut value = 0_u64;
    let mut shift = 0;
    loop {
        let byte = *bytes.get(*at).ok_or("a change file ended early")?;
        *at += 1;
        value |= u64::from(byte & 0x7f).checked_shl(shift).unwrap_or(0);
        if byte < 0x80 {
            return Ok(value);
        }
        shift += 7;
        if shift > 63 {
            return Err("a page index number is too long".into());
        }
    }
}
thread_local! {
    /// The audit rebuilds an epoch every time a file lands or a reply is released, and
    /// decompressing and checking each file every time took several times as long as
    /// the rest of a storm. Parsing is a pure function of the bytes, so this only ever
    /// repeats an answer. A failure is not kept. The size limit keeps long soaks small.
    static PARSED: RefCell<BTreeMap<Vec<u8>, Rc<File>>> = const { RefCell::new(BTreeMap::new()) };
}
const PARSED_FILES: usize = 512;

fn parse_file(bytes: &[u8]) -> Result<Rc<File>> {
    if let Some(file) = PARSED.with_borrow(|parsed| parsed.get(bytes).cloned()) {
        return Ok(file);
    }
    let file = Rc::new(parse_new_file(bytes)?);
    PARSED.with_borrow_mut(|parsed| {
        if parsed.len() >= PARSED_FILES {
            parsed.clear();
        }
        parsed.insert(bytes.to_vec(), file.clone());
    });
    Ok(file)
}
/// How many pages one file holds.
pub fn page_count(bytes: &[u8]) -> Result<usize> {
    Ok(parse_file(bytes)?.pages.len())
}
/// Everything the format promises about one file, on its own.
fn parse_new_file(bytes: &[u8]) -> Result<File> {
    if bytes.get(..4) != Some(MAGIC) {
        return Err("not an LTX file".into());
    }
    if be_u32(bytes, 4)? != 0 || be_u32(bytes, 8)? != PAGE {
        return Err("an LTX file with flags, or with another page size".into());
    }
    let db_pages = be_u32(bytes, 12)?;
    let (min, max) = (be_u64(bytes, 16)?, be_u64(bytes, 24)?);
    let snapshot = min == 1;
    let pre_apply = be_u64(bytes, 40)?;
    if min == 0 || max < min || !(snapshot || min == max) {
        return Err(format!("a change file with TXIDs {min} to {max}"));
    }
    if (snapshot && pre_apply != 0) || (!snapshot && pre_apply & FLAG == 0) {
        return Err("a change file with a bad pre-apply checksum".into());
    }
    if bytes.get(48..100) != Some(&[0; 52]) {
        return Err("a change file with WAL fields, a node ID or reserved bytes".into());
    }

    let mut file_crc = crc(0, &bytes[..100]);
    let mut pages = vec![];
    let mut index = vec![];
    let mut at = 100;
    loop {
        let head = bytes.get(at..at + 6).ok_or("a change file ended early")?;
        file_crc = crc(file_crc, head);
        if head == [0; 6] {
            at += 6;
            break;
        }
        let number = be_u32(bytes, at)?;
        let beyond = number == 0 || number > db_pages || number == LOCK_PAGE;
        if beyond || pages.last().is_some_and(|(last, _, _)| number <= *last) {
            return Err(format!("page {number} is out of place"));
        }
        if head[4..] != [0, 1] {
            return Err(format!("page {number} is not a sized block"));
        }
        let size = be_u32(bytes, at + 6)?;
        file_crc = crc(file_crc, &bytes[at + 6..at + 10]);
        let page = expand(
            bytes
                .get(at + 10..at + 10 + size)
                .ok_or("a page ended early")?,
        )?;
        file_crc = crc(file_crc, &page);
        index.extend_from_slice(&[number as u64, at as u64, 10 + size as u64]);
        let checksum = page_checksum(number, &page);
        pages.push((number, page, checksum));
        at += 10 + size;
    }
    let index_at = at;
    for want in index {
        if read_varint(bytes, &mut at)? != want {
            return Err("the page index does not match the pages".into());
        }
    }
    if read_varint(bytes, &mut at)? != 0 {
        return Err("the page index goes on after its last page".into());
    }
    if be_u64(bytes, at)? != (at - index_at) as u64 {
        return Err("the page index has the wrong size".into());
    }
    if bytes.len() != at + 8 + 16 {
        return Err("a change file has the wrong length".into());
    }
    file_crc = crc(file_crc, &bytes[index_at..at + 8 + 8]);
    let post_apply = be_u64(bytes, at + 8)?;
    if be_u64(bytes, at + 16)? != FLAG | file_crc {
        return Err("a change file fails its file checksum".into());
    }
    if post_apply & FLAG == 0 {
        return Err("a change file with a bad post-apply checksum".into());
    }
    if snapshot {
        let want = (1..=db_pages).filter(|n| *n != LOCK_PAGE);
        if !want.eq(pages.iter().map(|(number, _, _)| *number)) {
            return Err("a snapshot does not hold every page".into());
        }
    }
    Ok(File {
        snapshot,
        db_pages,
        pre_apply,
        post_apply,
        pages,
    })
}

/// The database image these files rebuild to: the unbroken run from TXID 1, from its
/// newest snapshot on. `None` when there is no TXID 1.
pub fn rebuild_image(files: &BTreeMap<u64, Vec<u8>>) -> Result<Option<Vec<u8>>> {
    let run: Vec<&Vec<u8>> = (1..).map_while(|txid| files.get(&txid)).collect();
    if run.is_empty() {
        return Ok(None);
    }
    // Everything before the newest snapshot gets overwritten.
    let newest = run
        .iter()
        .rposition(|bytes| read_header(bytes).is_ok_and(|h| h.snapshot))
        .unwrap_or(0);
    Ok(Some(apply(run[newest..].iter().map(|b| b.as_slice()))?))
}
/// Apply files in order. A snapshot starts over. Each file's checksums must agree with
/// the database as it stands here, whatever storage thought it was.
pub fn apply<'a>(files: impl Iterator<Item = &'a [u8]>) -> Result<Vec<u8>> {
    let zeros = [0; PAGE];
    let mut image = vec![];
    let mut checksums = BTreeMap::new();
    let mut rolling = None;
    for bytes in files {
        let file = parse_file(bytes)?;
        if file.snapshot {
            image.clear();
            checksums.clear();
        } else if rolling != Some(file.pre_apply) {
            return Err(format!(
                "a file starts from checksum {:016x}, and the database has {rolling:016x?}",
                file.pre_apply
            ));
        }
        let old = image.len() / PAGE;
        image.resize(file.db_pages * PAGE, 0);
        checksums.split_off(&(file.db_pages + 1));
        let mut held = file.pages.iter().map(|(number, _, _)| *number).peekable();
        for number in old + 1..=file.db_pages {
            while held.next_if(|h| *h < number).is_some() {}
            if number != LOCK_PAGE && held.peek() != Some(&number) {
                checksums.insert(number, page_checksum(number, &zeros));
            }
        }
        for (number, page, checksum) in &file.pages {
            let at = (number - 1) * PAGE;
            image[at..at + PAGE].copy_from_slice(page);
            checksums.insert(*number, *checksum);
        }
        let now = checksums.values().fold(FLAG, |all, sum| FLAG | (all ^ sum));
        if now != file.post_apply {
            return Err(format!(
                "a file says it leaves checksum {:016x}, and the database has {now:016x}",
                file.post_apply
            ));
        }
        rolling = Some(now);
    }
    Ok(image)
}

/// What the reserved timer tables and the test actor's timer rows hold in an image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimerImage {
    pub rows: Vec<temperd_storage::db::TimerRow>,
    pub current: Option<String>,
    /// Settings whose firing is saved.
    pub fired: BTreeSet<u64>,
    /// Settings cancelled or replaced.
    pub ended: BTreeSet<u64>,
    /// Settings with a write from a failed firing, which no saved state may hold.
    pub undone: BTreeSet<u64>,
}

/// Read the timer tables through plain SQL, sharing nothing with the production reader.
pub fn read_timers(mut image: Vec<u8>) -> Result<TimerImage> {
    let text = |e: rusqlite::Error| e.to_string();
    if image.len() < 100 {
        return Err("a database image is too short".into());
    }
    image[18] = 1;
    image[19] = 1;
    let mut c = Connection::open_in_memory().map_err(text)?;
    let size = image.len();
    c.deserialize_read_exact(MAIN_DB, image.as_slice(), size, true)
        .map_err(text)?;
    let mut out = TimerImage {
        current: c
            .query_row("SELECT current FROM _temperd_wake", [], |r| r.get(0))
            .map_err(text)?,
        ..TimerImage::default()
    };
    let mut rows = c
        .prepare(
            "SELECT name, deadline_ms, payload, retries_left, attempt, generation, gave_up
             FROM _temperd_timers ORDER BY deadline_ms, name",
        )
        .map_err(text)?;
    let read = rows
        .query_map([], |r| {
            Ok(temperd_storage::db::TimerRow {
                name: r.get(0)?,
                deadline_ms: r.get::<_, i64>(1)? as u64,
                payload: r.get(2)?,
                retries_left: r.get::<_, i64>(3)? as u32,
                attempt: r.get::<_, i64>(4)? as u32,
                generation: r.get::<_, i64>(5)? as u64,
                gave_up: r.get::<_, i64>(6)? != 0,
            })
        })
        .map_err(text)?;
    for row in read {
        out.rows.push(row.map_err(text)?);
    }
    drop(rows);
    let mut kv = c
        .prepare("SELECT key FROM _temperd_kv WHERE key >= CAST('timer/' AS BLOB) ORDER BY key")
        .map_err(text)?;
    let keys = kv.query_map([], |r| r.get::<_, Vec<u8>>(0)).map_err(text)?;
    for key in keys {
        let key = key.map_err(text)?;
        let Ok(key) = std::str::from_utf8(&key) else {
            continue;
        };
        let Some(rest) = key.strip_prefix("timer/") else {
            break;
        };
        let Some((kind, setting)) = rest.split_once('/') else {
            continue;
        };
        // Another type's row can sit under this prefix.
        let Some(setting) = digits(setting) else {
            continue;
        };
        match kind {
            "fired" => out.fired.insert(setting),
            "ended" => out.ended.insert(setting),
            "undone" => out.undone.insert(setting),
            _ => false,
        };
    }
    drop(kv);
    Ok(out)
}

/// One row of `_temperd_kv` in a database image, read through plain SQL.
pub fn read_value(mut image: Vec<u8>, key: &[u8]) -> Result<Option<Vec<u8>>> {
    let text = |e: rusqlite::Error| e.to_string();
    if image.len() < 100 {
        return Err("a database image is too short".into());
    }
    image[18] = 1;
    image[19] = 1;
    let mut c = Connection::open_in_memory().map_err(text)?;
    let size = image.len();
    c.deserialize_read_exact(MAIN_DB, image.as_slice(), size, true)
        .map_err(text)?;
    c.query_row("SELECT value FROM _temperd_kv WHERE key = ?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(text)
}

/// What the test actor's tables hold in a database image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActorState {
    pub log: Vec<u64>,
    pub blobs: BTreeSet<u64>,
    /// Every row, whichever actor wrote it, as [`hash_rows`] makes it.
    pub rows: u64,
}

/// A hash of these rows, in any order, which no rows make zero.
pub fn hash_rows<'a>(rows: impl Iterator<Item = &'a (Vec<u8>, Vec<u8>)>) -> u64 {
    let hash = |(key, value): &(Vec<u8>, Vec<u8>)| {
        let lengths = [key.len(), value.len()].map(|length| length as u64);
        let bytes = lengths.iter().flat_map(|length| length.to_le_bytes());
        bytes
            .chain(key.iter().copied())
            .chain(value.iter().copied())
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, byte| {
                (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            })
    };
    rows.map(hash).fold(0, u64::wrapping_add)
}
/// Read an image through SQLite, on no disk at all.
pub fn read_image(image: Vec<u8>) -> Result<ActorState> {
    Ok(read_image_at(image)?.0)
}
thread_local! {
    /// A file landing has the audit and the trace check each rebuild the same image and read it through
    /// a new database. Its answer is a pure function of the bytes, so within a run this only ever repeats
    /// one. A failure is not kept. The size limit keeps long soaks small.
    static READ: RefCell<BTreeMap<Vec<u8>, (ActorState, u64)>> = const { RefCell::new(BTreeMap::new()) };
}
const READ_IMAGES: usize = 64;

/// A new run reads its images anew. Reading through a database can draw on SQLite's one random generator,
/// so a run that found an image an earlier run had read would draw less, every log it wrote after that
/// would have other salts, and two runs of one seed in a process would differ on disk.
pub(crate) fn forget_images_read() {
    READ.with_borrow_mut(BTreeMap::clear);
}

/// The image's state, and the commit number stored with it in `_temperd_meta`.
fn read_image_at(image: Vec<u8>) -> Result<(ActorState, u64)> {
    if let Some(found) = READ.with_borrow(|read| read.get(&image).cloned()) {
        return Ok(found);
    }
    let found = read_new_image(image.clone())?;
    READ.with_borrow_mut(|read| {
        if read.len() >= READ_IMAGES {
            read.clear();
        }
        read.insert(image, found.clone());
    });
    Ok(found)
}
fn read_new_image(mut image: Vec<u8>) -> Result<(ActorState, u64)> {
    let text = |e: rusqlite::Error| e.to_string();
    if image.len() < 100 {
        return Err("a database image is too short".into());
    }
    // The header marks the image as WAL mode. An in-memory database has no log.
    image[18] = 1;
    image[19] = 1;
    let mut c = Connection::open_in_memory().map_err(text)?;
    let size = image.len();
    c.deserialize_read_exact(MAIN_DB, image.as_slice(), size, true)
        .map_err(text)?;
    let table: Option<String> = c
        .query_row(
            "SELECT name FROM sqlite_master WHERE name = '_temperd_kv'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(text)?;
    let mut state = ActorState::default();
    if table.is_none() {
        return Ok((state, 0));
    }
    let mut query = c
        .prepare("SELECT key, value FROM _temperd_kv ORDER BY key")
        .map_err(text)?;
    let rows = query
        .query_map([], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
        })
        .map_err(text)?;
    for row in rows {
        let (key, value) = row.map_err(text)?;
        if let Some(id) = log_row(&key, &value) {
            state.log.push(id);
        } else if let Some(id) = key
            .strip_prefix(b"blob/")
            .and_then(|id| std::str::from_utf8(id).ok())
            .and_then(digits)
        {
            state.blobs.insert(id);
        }
        state.rows = state
            .rows
            .wrapping_add(hash_rows(std::iter::once(&(key, value))));
    }
    drop(query);
    let seq: i64 = c
        .query_row("SELECT seq FROM _temperd_meta", [], |r| r.get(0))
        .map_err(text)?;
    Ok((state, seq as u64))
}
/// Every row of an image's `_temperd_kv`, key and value, in key order, read through SQLite on no disk at all, as
/// [`read_image`] reads them: what an independent reader of the bucket finds an actor holds. Nothing when it has no
/// `_temperd_kv` (v2's own patch, decision 188). Each read is through a new database, as `read_new_image`'s is, so a
/// judge that reads mid-run may move SQLite's one random generator, as the audit's and the trace check's reads do.
pub fn read_rows(image: Vec<u8>) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    rows_of_image(image, false).map_err(|unread| unread.said)
}
/// Why an image's rows were not read: what was said, and whether SQLite called the image corrupt or not a database
/// (`temperd_storage::written::corrupt`), as a byte a fault changed makes it (v2's own patch, t-v2-dst-corrupt-excuse),
/// or its schema is not temperd's own (`temperd_storage::db::foreign_schema`, t-v2-temperd-schema-damage).
#[derive(Debug)]
pub struct Unread {
    pub said: String,
    pub corrupt: bool,
}
impl From<rusqlite::Error> for Unread {
    fn from(error: rusqlite::Error) -> Self {
        Self {
            corrupt: temperd_storage::written::corrupt(&error),
            said: error.to_string(),
        }
    }
}
/// As [`read_rows`], with a page cache that holds the whole image, so that reading it pushes no page of any other
/// connection out of the page cache SQLite shares among the process's connections, and leaves none of them changed: an
/// observer's read (v2's own patch, decision 217). The cache's size is given in pages, every page of the image and 16
/// more, which SQLite takes as given (a size in KiB it divides by a page and its header, so that would hold fewer). The
/// cache is the database's from its first statement on, and only the schema's own pages are read before it is set.
pub fn read_rows_apart(image: Vec<u8>) -> std::result::Result<Vec<Row>, Unread> {
    rows_of_image(image, true)
}
fn rows_of_image(mut image: Vec<u8>, apart: bool) -> std::result::Result<Vec<Row>, Unread> {
    if image.len() < 100 {
        return Err(Unread {
            said: "a database image is too short".into(),
            corrupt: false,
        });
    }
    // The header marks the image as WAL mode. An in-memory database has no log.
    image[18] = 1;
    image[19] = 1;
    let mut c = Connection::open_in_memory()?;
    let size = image.len();
    c.deserialize_read_exact(MAIN_DB, image.as_slice(), size, true)?;
    if apart {
        // In pages, as a positive cache_size reads: every page of the image, and a margin.
        let pages = i64::try_from(size.div_ceil(temperd_storage::ltx::PAGE_SIZE))
            .unwrap_or(i64::MAX)
            .saturating_add(16);
        c.pragma_update(None, "cache_size", pages)?;
    }
    // A schema that is not temperd's own is what no temperd wrote, as a node's open finds it.
    if let Some(said) = temperd_storage::db::foreign_schema(&c)? {
        return Err(Unread {
            said,
            corrupt: true,
        });
    }
    let table: Option<String> = c
        .query_row(
            "SELECT name FROM sqlite_master WHERE name = '_temperd_kv'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if table.is_none() {
        return Ok(Vec::new());
    }
    let mut query = c.prepare("SELECT key, value FROM _temperd_kv ORDER BY key")?;
    let rows = query.query_map([], |r| {
        Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?))
    })?;
    rows.map(|row| row.map_err(Unread::from)).collect()
}
/// Every row these files of one epoch rebuild to, as [`read_rows`] reads them. `None` when there is no TXID 1
/// (v2's own patch, decision 188).
pub fn rebuild_rows(files: &BTreeMap<u64, Vec<u8>>) -> Result<Option<Vec<Row>>> {
    rebuild_image(files)?.map(read_rows).transpose()
}
/// What a restore of the actor whose files sit under this prefix would hold, from these stored objects: the rows of its
/// newest epoch with a TXID 1, as the audit chooses a restorable image (`restorable_image`). `None` when no epoch of
/// its files has one. Objects of other actors, and of an actor whose name starts with this one's, are not its own
/// (v2's own patch, decision 188).
pub fn restorable_rows<'a>(
    actor_prefix: &str,
    objects: impl Iterator<Item = (&'a str, &'a [u8])>,
) -> Result<Option<Vec<Row>>> {
    let mut epochs: BTreeMap<u64, BTreeMap<u64, Vec<u8>>> = BTreeMap::new();
    for (key, bytes) in objects {
        if let Some(file) = parse_file_key(key).filter(|file| file.actor_prefix == actor_prefix) {
            epochs
                .entry(file.epoch)
                .or_default()
                .insert(file.txid, bytes.to_vec());
        }
    }
    let newest = epochs
        .into_iter()
        .rev()
        .find(|(_, files)| files.contains_key(&1));
    newest.map_or(Ok(None), |(_, files)| rebuild_rows(&files))
}
/// What these files of one epoch rebuild to. `None` when there is no TXID 1.
pub fn rebuild_state(files: &BTreeMap<u64, Vec<u8>>) -> Result<Option<ActorState>> {
    rebuild_image(files)?.map(read_image).transpose()
}
/// As [`rebuild_state`], with the commit number the rebuilt pages hold.
pub fn rebuild_commit(files: &BTreeMap<u64, Vec<u8>>) -> Result<Option<(ActorState, u64)>> {
    rebuild_image(files)?.map(read_image_at).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_key_forms_and_refuses_other_objects() {
        assert_eq!(
            parse_file_key("actors/a/b/e7/13"),
            Some(FileKey {
                actor_prefix: "actors/a/b".into(),
                epoch: 7,
                txid: 13,
                snapshot: false,
            })
        );
        assert!(parse_file_key("actors/a/e7/1.snapshot").unwrap().snapshot);
        assert_eq!(parse_file_key("actors/a/owner.json"), None);
        assert_eq!(parse_file_key("leases/1.json"), None);
        assert_eq!(parse_file_key("actors/a/e7/x"), None);
    }

    /// An image with rows, as SQLite writes one, and one with no `_temperd_kv` at all.
    fn image_with(rows: &[(&[u8], &[u8])]) -> Vec<u8> {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE _temperd_kv (key BLOB PRIMARY KEY, value BLOB NOT NULL)")
            .unwrap();
        for (key, value) in rows {
            c.execute(
                "INSERT INTO _temperd_kv (key, value) VALUES (?1, ?2)",
                (key, value),
            )
            .unwrap();
        }
        c.serialize(MAIN_DB).unwrap().to_vec()
    }

    #[test]
    fn read_rows_gives_back_each_row_an_image_holds_in_key_order() {
        let image = image_with(&[
            (b"log/2", b"two"),
            (b"blob/7", b"seven"),
            (b"log/1", b"one"),
        ]);
        assert_eq!(
            read_rows(image).unwrap(),
            vec![
                (b"blob/7".to_vec(), b"seven".to_vec()),
                (b"log/1".to_vec(), b"one".to_vec()),
                (b"log/2".to_vec(), b"two".to_vec()),
            ]
        );
        let none = Connection::open_in_memory().unwrap();
        none.execute_batch("CREATE TABLE other (x INTEGER)")
            .unwrap();
        assert_eq!(
            read_rows(none.serialize(MAIN_DB).unwrap().to_vec()).unwrap(),
            vec![]
        );
    }

    #[test]
    fn an_image_whose_schema_a_flipped_bit_breaks_reads_as_corrupt() {
        let mut image = image_with(&[(b"log/1", b"one")]);
        // errands.qnt seed 8: a fault turned the space of "value BLOB" into "!" on a node's disk.
        let at = image
            .windows(10)
            .position(|bytes| bytes == b"value BLOB")
            .unwrap();
        image[at + 5] ^= b' ' ^ b'!';
        let unread = read_rows_apart(image).unwrap_err();
        assert!(unread.corrupt, "{}", unread.said);
        assert!(
            unread.said.contains("malformed database schema"),
            "{}",
            unread.said
        );
        // A failure SQLite didn't answer as corruption is not one.
        assert!(!read_rows_apart(vec![0; 10]).unwrap_err().corrupt);
    }
}
