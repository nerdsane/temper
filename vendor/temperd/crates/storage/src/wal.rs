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
}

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
