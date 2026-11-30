//! The storage core's code probes. See `temperd_probe`.

temperd_probe::probes! {
    /// Rare branches the storage core records when it takes them.
    pub enum Probe {
        ReusedLocalFile => "storage: reused the local file",
        NewActor => "storage: restore found a new actor",
        RestoreFromBucket => "storage: restored from the bucket",
        ListingPaged => "storage: listing took more than one page",
        UnknownObjectName => "storage: listing held an unknown name",
        ListedObjectGone => "storage: a listed object was gone",
        FileQueuedBehindUpload => "storage: a file waited behind an upload",
        UploadConflict => "storage: upload conflicted",
        UploadFoundStored => "storage: conflicted upload was already stored",
        UploadFoundDifferent => "storage: a different file held the TXID",
        UploadReadBackMissing => "storage: conflicted upload read back missing",
        ListRetried => "storage: listing retried",
        FetchRetried => "storage: fetch retried",
        UploadRetried => "storage: upload retried",
        ReadBackRetried => "storage: read-back retried",
        RequestTimedOut => "storage: request timed out",
        BoundToStoredFile => "storage: reply bound to a file already stored",
        FinalStored => "storage: final snapshot stored",
    }
}
