//! Bounded per-request local disk spool for streaming `PUT /$value` blob uploads (S-READ-08).
//!
//! Each accepted upload streams incoming body chunks into its own exclusively created temp file under
//! `{data}/uploads/` while hashing SHA-256 on the fly, then streams from that file straight to the object store in
//! `UPLOAD_STREAM_CHUNK` chunks. Peak RAM per upload stays `O(UPLOAD_STREAM_CHUNK)` (64 KiB). Dropping the spool removes
//! the file immediately; [`clean_upload_spool`] removes any leftover files from a prior crash at node boot.

use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use temper_ir::limits::UPLOAD_STREAM_CHUNK;

use crate::{IoFailure, failed, make_directories, unique_suffix};

/// Directory name under a node's `--data` root that holds ephemeral upload spools.
pub const UPLOAD_SPOOL_DIR: &str = "uploads";

/// Removes any stale spool files left in `directory` by a previous process crash.
pub fn clean_upload_spool(directory: &str) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            drop(fs::remove_file(path));
        }
    }
}

/// An exclusively created temporary file for one in-flight streaming upload, removed automatically on drop.
pub struct UploadSpool {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
    reader: Option<File>,
}

impl UploadSpool {
    /// Creates a fresh unique spool file inside `directory`.
    pub fn in_directory(directory: &str) -> Result<Self, IoFailure> {
        let doing = "creating an upload spool file";
        make_directories(directory)?;
        for _ in 0..u8::BITS {
            let path = Path::new(directory).join(format!("upload-{}", unique_suffix()));
            match fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => {
                    let cap = usize::try_from(UPLOAD_STREAM_CHUNK.value().0).unwrap_or(usize::MAX);
                    return Ok(Self {
                        path,
                        writer: Some(BufWriter::with_capacity(cap, file)),
                        reader: None,
                    });
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(failed(doing)(error)),
            }
        }
        Err(IoFailure {
            doing,
            kind: ErrorKind::AlreadyExists,
        })
    }

    /// Appends one streamed chunk to the spool file.
    pub fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), IoFailure> {
        let Some(writer) = self.writer.as_mut() else {
            return Err(IoFailure {
                doing: "writing to an upload spool file",
                kind: ErrorKind::Other,
            });
        };
        writer
            .write_all(bytes)
            .map_err(failed("writing to an upload spool file"))
    }

    /// Flushes buffered writes and rewinds the spool file to offset 0 for streaming to the object store.
    pub fn finish_writing(&mut self) -> Result<(), IoFailure> {
        let doing = "flushing an upload spool file";
        let Some(writer) = self.writer.take() else {
            return Err(IoFailure {
                doing,
                kind: ErrorKind::Other,
            });
        };
        let mut file = writer.into_inner().map_err(|error| failed(doing)(error.into_error()))?;
        file.seek(SeekFrom::Start(0)).map_err(failed(doing))?;
        self.reader = Some(file);
        Ok(())
    }
}

impl Read for UploadSpool {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(file) = self.reader.as_mut() else {
            return Err(io::Error::other("upload spool not rewound for reading"));
        };
        file.read(buf)
    }
}

impl Drop for UploadSpool {
    fn drop(&mut self) {
        self.writer.take();
        self.reader.take();
        drop(fs::remove_file(&self.path));
    }
}
