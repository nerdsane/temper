//! The timers core's code probes. See `temperd_probe`.

temperd_probe::probes! {
    /// Rare branches the timers core records when it takes them.
    pub enum Probe {
        RequestTimedOut => "timers: a request timed out",
        EntryConflict => "timers: an entry PUT answered conflict",
        EntrySentAgain => "timers: an entry PUT was sent again",
        EntryLimit => "timers: a run failed at the entry limit",
        PlannedAfterLeaving => "timers: a run planned after its actor left",
        EntryCleared => "timers: the last timer cleared the entry",
        EntryMoved => "timers: a reconcile stored a new entry",
        EarlierEntry => "timers: an earlier minute stored a new entry",
        RollbackDeletedEntry => "timers: a rollback deleted the entry it took",
        RebuildKeptSequence => "timers: a rebuild kept the sequence",
        ReconcileQueued => "timers: a reconcile was queued",
        WakeLoaded => "timers: a wake loaded an actor",
        WakeJoinedWaiting => "timers: a second wake waited for a load",
        WakeFromCurrent => "timers: a wake came from the current entry",
        WakeFromOther => "timers: a wake from another entry queued a cleanup",
        LoadRefused => "timers: a wake's load was refused",
        ListingFailed => "timers: a listing failed",
        ListingPaged => "timers: a listing went on to another page",
        SkippedKey => "timers: a scan skipped a key that did not parse",
        StoppedAtNotDue => "timers: a scan stopped at a key not due",
        WakeLimit => "timers: a scan stopped at its wake limit",
        WakeBackedOff => "timers: an entry waited out its backoff",
        WakeAgain => "timers: an entry was woken again",
        GoneEntryForgotten => "timers: a gone entry left the scanner's memory",
        ScannerCreated => "timers: a scanner record was created",
        ScannerExpired => "timers: an expired scanner record was taken",
        ScannerUnreadable => "timers: a scanner record did not parse",
        ScannerReadUnknown => "timers: a scanner read had no answer",
        ScannerSeen => "timers: another node holds the scanner record",
        ScannerLost => "timers: a scanner lost its record",
        ScannerWriteLost => "timers: a scanner write did not win",
        ScannerWon => "timers: a node won the scanner election",
    }
}
