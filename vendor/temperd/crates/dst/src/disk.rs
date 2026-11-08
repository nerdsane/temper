//! The simulated disk, as the storage layer sees a disk.
use std::sync::Arc;
use temperd_simdisk::SimDisk;
use temperd_storage::db::{LocalDisk, LocalFiles};

#[derive(Debug)]
struct SimFiles(SimDisk);

impl LocalFiles for SimFiles {
    fn read(&self, path: &str) -> Vec<u8> {
        self.0.read(path)
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        if !self.0.spend_write() {
            return Err("the disk failed".to_owned());
        }
        self.0.write(path, bytes);
        Ok(())
    }
    fn create_dir_all(&self, _path: &str) -> Result<(), String> {
        Ok(())
    }
    fn remove_all(&self, path: &str) -> Result<(), String> {
        if !self.0.spend_write() {
            return Err("the disk failed".to_owned());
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
