//! The execution core's code probes. See `temperd_probe`.

temperd_probe::probes! {
    /// Rare branches the execution core records when it takes them.
    pub enum Probe {
        RefusedNotAdmitting => "execution: refused, not admitting",
        RefusedMailboxFull => "execution: refused, mailbox full",
        RefusedAtCapacity => "execution: refused at capacity",
        LoadBehindLeftoverWork => "execution: load waited behind leftover work",
        LoadingLimitReached => "execution: loads held at the loading limit",
        NodeFull => "execution: node full, loads wait for room",
        WakeLeftRoom => "execution: loads with no message wait, leaving the last places to messages",
        ClosedToMakeRoom => "execution: idle actor closed to make room",
        Routed => "execution: claim routed elsewhere",
        HookFinishedTooLate => "execution: hook finished after its activation ended",
        HookFailed => "execution: hook failed",
        HookTimedOut => "execution: hook ran past its limit",
        ReturnedAfterFence => "execution: handler returned after a fence",
        OkPastLimit => "execution: handler returned OK past its limit",
        HandlerCancelled => "execution: handler cancelled at an await",
        CommitAfterFence => "execution: commit landed after a fence",
        CommitFailed => "execution: commit failed",
        HandlerRolledBack => "execution: handler rolled back",
        FenceDroppedTickets => "execution: fence failed held replies",
        FenceCancelledHandler => "execution: fence cancelled a running handler",
        FenceCancelledHook => "execution: fence cancelled a hook",
        CloseRefused => "execution: close refused",
        DeadlinePassed => "execution: handler deadline passed",
        RoomWaitExpired => "execution: wait for room ran out",
        CloseRetried => "execution: refused close retried",
        IdleClose => "execution: idle actor closed",
        HandedOffAtShutdown => "execution: handed off at shutdown",
        LogFull => "execution: handler held back by a full log",
        LogReset => "execution: log became resettable",
    }
}
