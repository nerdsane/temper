//! Reads SQLite's write-ahead log file, using the same validity rules SQLite's own
//! recovery uses: a frame counts only if its salts match the header and the running
//! checksum holds, so frames left over from before a reset or a rollback are not read.
use crate::ltx::PAGE_SIZE;

const HEADER: usize = 32;
const FRAME_HEADER: usize = 24;
/// One frame of the log: its header and the page it holds.
pub const FRAME: usize = FRAME_HEADER + PAGE_SIZE;

/// One frame the log holds, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The page it holds a copy of.
    pub page: u32,
    /// Database size in pages after this commit. Zero for a frame inside a transaction.
    pub commit_size: u32,
    /// Offset of the page bytes within the log.
    pub data_at: usize,
}

/// One generation of the log: everything between two resets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wal {
    /// The salts change whenever SQLite resets the log.
    pub salts: Option<(u32, u32)>,
    /// Each frame that counts, in order.
    pub frames: Vec<Frame>,
}

impl Wal {
    /// The frames these bytes of a log hold that count, by the rules above.
    pub fn parse(bytes: &[u8]) -> Self {
        let mut out = Self::default();
        if bytes.len() < HEADER {
            return out;
        }
        let magic = be(bytes, 0);
        let big = match magic {
            0x377f0682 => false,
            0x377f0683 => true,
            _ => return out,
        };
        if be(bytes, 8) as usize != PAGE_SIZE {
            return out;
        }
        let (mut a, mut b) = checksum(big, &bytes[..24], 0, 0);
        if (a, b) != (be(bytes, 24), be(bytes, 28)) {
            return out;
        }
        let salts = (be(bytes, 16), be(bytes, 20));
        out.salts = Some(salts);
        let mut at = HEADER;
        while at + FRAME <= bytes.len() {
            if (be(bytes, at + 8), be(bytes, at + 12)) != salts {
                break;
            }
            let (x, y) = checksum(big, &bytes[at..at + 8], a, b);
            let (x, y) = checksum(big, &bytes[at + FRAME_HEADER..at + FRAME], x, y);
            if (x, y) != (be(bytes, at + 16), be(bytes, at + 20)) {
                break;
            }
            (a, b) = (x, y);
            out.frames.push(Frame {
                page: be(bytes, at),
                commit_size: be(bytes, at + 4),
                data_at: at + FRAME_HEADER,
            });
            at += FRAME;
        }
        out
    }
    /// How many frames end at the last commit mark. Anything after it belongs to a
    /// transaction still open, whose pages SQLite pushed out of its cache early.
    pub fn committed(&self) -> usize {
        self.frames
            .iter()
            .rposition(|f| f.commit_size != 0)
            .map_or(0, |i| i + 1)
    }
    /// The log's bytes from its start as far as its frames can count, from `read(at, len)`, which gives `len` bytes of
    /// the log from `at`, or fewer where it ends. SQLite resets the log in place and never shortens its file, so after a
    /// burst the file can hold far more frames of earlier generations than the log does (98 MB on a node whose log
    /// limit is 1,024 frames, 6 December). A parse stops at the first frame under other salts than the header's, so
    /// this probes only frame headers' salts, doubling from `FIRST_READ_FRAMES`, then reads the log once up to the
    /// first frame that cannot count, and not the rest. A read that fails fails this, and none of the log is told. It checksums no page: `begin_read` calls it under the lock
    /// handlers take, and parsing waits for `note_log`. [`Self::parse`] of what it returns is its parse of the whole
    /// file, offsets alike; a read that finds the log grown past the probe since reads again, further.
    pub fn counted_bytes<E>(
        read: impl Fn(usize, usize) -> Result<Vec<u8>, E>,
    ) -> Result<Vec<u8>, E> {
        let head = read(0, HEADER)?;
        let Some(salts) = header_salts(&head) else {
            return Ok(head);
        };
        let mut frames = FIRST_READ_FRAMES;
        while frame_salts(&read(frame_at(frames), FRAME_HEADER)?) == Some(salts) {
            frames = frames.saturating_mul(2);
        }
        loop {
            let len = frame_at(frames).saturating_add(FRAME);
            let bytes = read(0, len)?;
            let last = bytes.get(frame_at(frames)..).and_then(frame_salts);
            if bytes.len() < len || header_salts(&bytes).is_none_or(|salts| last != Some(salts)) {
                return Ok(bytes);
            }
            frames = frames.saturating_mul(2);
        }
    }
}

/// Where the last of the first `frames` frames starts.
const fn frame_at(frames: usize) -> usize {
    HEADER.saturating_add(frames.saturating_sub(1).saturating_mul(FRAME))
}

/// The salts of a log whose header these bytes start with, if it is one `Wal::parse` reads.
fn header_salts(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.get(..HEADER)?;
    let big = match be(header, 0) {
        0x377f0682 => false,
        0x377f0683 => true,
        _ => return None,
    };
    let valid = be(header, 8) as usize == PAGE_SIZE
        && checksum(big, &header[..24], 0, 0) == (be(header, 24), be(header, 28));
    valid.then(|| (be(header, 16), be(header, 20)))
}

/// The salts of the frame whose header these bytes start with, if they hold one.
fn frame_salts(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.get(..FRAME_HEADER)?;
    Some((be(header, 8), be(header, 12)))
}

/// How many frames [`Wal::counted_bytes`] reads first: execution's default log limit, at which handlers wait for the
/// log to reset, so one read takes a log kept under it. Any number gives the same bytes in the end.
const FIRST_READ_FRAMES: usize = 1_024;

fn be(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn checksum(big: bool, data: &[u8], mut a: u32, mut b: u32) -> (u32, u32) {
    let (words, _) = data.as_chunks::<8>();
    for word in words {
        let x: [u8; 4] = word[..4].try_into().unwrap();
        let y: [u8; 4] = word[4..].try_into().unwrap();
        let (x, y) = if big {
            (u32::from_be_bytes(x), u32::from_be_bytes(y))
        } else {
            (u32::from_le_bytes(x), u32::from_le_bytes(y))
        };
        a = a.wrapping_add(x).wrapping_add(b);
        b = b.wrapping_add(y).wrapping_add(a);
    }
    (a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A log under these salts with `frames` frames, each a commit, as SQLite writes one.
    fn log(salts: (u32, u32), frames: usize) -> Vec<u8> {
        let mut out = vec![0u8; HEADER];
        out[..4].copy_from_slice(&0x377f_0682u32.to_be_bytes());
        out[8..12].copy_from_slice(&(PAGE_SIZE as u32).to_be_bytes());
        out[16..20].copy_from_slice(&salts.0.to_be_bytes());
        out[20..24].copy_from_slice(&salts.1.to_be_bytes());
        let (mut a, mut b) = checksum(false, &out[..24], 0, 0);
        out[24..28].copy_from_slice(&a.to_be_bytes());
        out[28..32].copy_from_slice(&b.to_be_bytes());
        for n in 0..frames {
            let mut frame = vec![(n % 251) as u8; FRAME];
            frame[..4].copy_from_slice(&(n as u32 + 1).to_be_bytes());
            frame[4..8].copy_from_slice(&(n as u32 + 1).to_be_bytes());
            frame[8..12].copy_from_slice(&salts.0.to_be_bytes());
            frame[12..16].copy_from_slice(&salts.1.to_be_bytes());
            (a, b) = checksum(false, &frame[..8], a, b);
            (a, b) = checksum(false, &frame[FRAME_HEADER..], a, b);
            frame[16..20].copy_from_slice(&a.to_be_bytes());
            frame[20..24].copy_from_slice(&b.to_be_bytes());
            out.extend_from_slice(&frame);
        }
        out
    }

    /// What `counted_bytes` returns from this file, and the bytes all its reads gave back.
    fn counted(file: &[u8]) -> (Vec<u8>, usize) {
        let total = Cell::new(0);
        let bytes = Wal::counted_bytes(|at, len| {
            let given = file
                .get(at..)
                .map_or(&[][..], |rest| &rest[..len.min(rest.len())]);
            total.set(total.get() + given.len());
            Ok::<_, std::convert::Infallible>(given.to_vec())
        });
        let Ok(bytes) = bytes;
        (bytes, total.get())
    }

    #[test]
    fn no_log_or_a_broken_header_reads_no_frame() {
        let mut broken = log((7, 8), 3);
        broken[24] ^= 1;
        for file in [Vec::new(), vec![0u8; 10], broken] {
            let (bytes, read) = counted(&file);
            assert_eq!(Wal::parse(&bytes), Wal::parse(&file));
            assert!(read <= HEADER, "read {read} bytes");
        }
    }

    #[test]
    fn a_log_reset_in_place_is_read_as_far_as_it_counts() {
        // A burst wrote 20,000 frames; the log was then reset and holds 10 under new salts, over the old tail.
        let mut file = log((1, 2), 20_000);
        let now = log((3, 4), 10);
        file[..now.len()].copy_from_slice(&now);
        let (bytes, read) = counted(&file);
        assert_eq!(Wal::parse(&bytes), Wal::parse(&file));
        assert_eq!(Wal::parse(&bytes).frames.len(), 10);
        assert!(
            read < file.len() / 10,
            "read {read} bytes of a {} byte file",
            file.len()
        );
    }

    #[test]
    fn a_log_longer_than_the_first_read_is_read_whole() {
        for frames in [
            0,
            1,
            FIRST_READ_FRAMES - 1,
            FIRST_READ_FRAMES,
            FIRST_READ_FRAMES + 1,
            5 * FIRST_READ_FRAMES,
        ] {
            let file = log((5, 6), frames);
            let (bytes, read) = counted(&file);
            assert_eq!(Wal::parse(&bytes), Wal::parse(&file), "{frames} frames");
            assert_eq!(Wal::parse(&bytes).frames.len(), frames);
            // Frame headers probed, and the log read once.
            assert!(
                read < file.len() + 16 * FRAME_HEADER + HEADER,
                "{frames} frames: read {read} bytes"
            );
        }
    }
}
