//! The simulated disk, as the storage layer sees a disk.
use std::sync::Arc;
use temperd_simdisk::SimDisk;
use temperd_storage::db::{LocalDisk, LocalFiles};
use temperd_storage::failure::Failure;

#[derive(Debug)]
struct SimFiles(SimDisk);

impl LocalFiles for SimFiles {
    fn read(&self, path: &str) -> Vec<u8> {
        self.0.read(path)
    }
    fn try_read(&self, path: &str) -> Result<Option<Vec<u8>>, Failure> {
        self.0
            .try_read(path)
            .map_err(|said| Failure::new(temperd_storage::failure::FailureKind::DiskRefused, said))
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), Failure> {
        if !self.0.spend_write() {
            return Err("the disk failed".into());
        }
        self.0
            .write_if_room(path, bytes)
            .map_err(|said| Failure::new(temperd_storage::failure::FailureKind::DiskRefused, said))
    }
    /// Nothing to make, since this disk holds paths and no directories, but a path a real disk
    /// refuses is refused here.
    fn create_dir_all(&self, path: &str) -> Result<(), Failure> {
        if temperd_simdisk::takes_name(path) {
            Ok(())
        } else {
            Err(temperd_simdisk::NAME_TOO_LONG.into())
        }
    }
    /// A path a real disk refuses is refused here before anything is spent, as the OS refuses it
    /// before it touches a file: `remove_dir_all` hears `ENAMETOOLONG`, which is no `NotFound`.
    fn remove_all(&self, path: &str) -> Result<(), Failure> {
        if !temperd_simdisk::takes_name(path) {
            return Err(temperd_simdisk::NAME_TOO_LONG.into());
        }
        if !self.0.spend_write() {
            return Err("the disk failed".into());
        }
        self.0.remove_all(&format!("{path}/"));
        Ok(())
    }
}

#[must_use]
pub fn local_disk(disk: &SimDisk) -> LocalDisk {
    LocalDisk {
        vfs: Some(disk.vfs().to_owned()),
        files: Arc::new(SimFiles(disk.clone())),
    }
}
