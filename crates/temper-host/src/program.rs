//! A node's program as it starts, in its order: `temper-serve` runs it on its node, and the simulator runs it on each of
//! its nodes, so the order is one piece of code. The node's turns at its apps' pointers begin with it. Then its first
//! start asks the cluster's log what it asks (S-CLUSTER-02, [`crate::start`]). Once that has ended, the node asks each app
//! it was started with what its control actor's log holds of its grants (S-POLICY-03, S-POLICY-04), and only then does its
//! outside work begin and does it hear the commits it confirms (S-WORK-07). It answers callers' requests once this has
//! ended (S-CLUSTER-03). The seam is a node's I/O and its threads: how it lists an actor's files, asks an actor, waits and
//! says what happened, and how its long-running parts begin.

use core::future::Future;

use temper_kernel::grants::FollowedGrants;
use temper_kernel::platform::CLUSTER_LOG;
use temper_kernel::scope::{InputError, RunningScope};
use temper_kernel::start::{OperatorConfig, StartReport};

use crate::start::{AtTheLog, StartWork, Starting};

/// What a node's program needs of the node it runs on, as it starts. What each listing, ask and wait is while under way
/// is a type the seam names, not a trait object, so what the program reaches through its seam is what that seam does:
/// a first start records the platform issuer, and nothing it calls may reach what makes a key or a credential
/// (checks/43-no-issuer reads a trait object as reaching everything that could stand behind it).
pub trait ProgramSeam: Send + Sync {
    /// What the node's long-running parts begin with, handed to the program when it begins and on to them.
    type Parts: Send;
    /// What a long-running part says when it could not begin.
    type Failed: Send;
    /// A listing of an actor's files under way: whether there are any, or `None` if the listing failed.
    type Listing<'a>: Future<Output = Option<bool>> + Send + 'a
    where
        Self: 'a;
    /// An ask of an actor under way: its reply, or `None` if none came.
    type Asking<'a>: Future<Output = Option<Vec<u8>>> + Send + 'a
    where
        Self: 'a;
    /// A wait under way.
    type Waiting<'a>: Future<Output = ()> + Send + 'a
    where
        Self: 'a;
    /// This node's first start under way.
    type Starting<'a>: Future<Output = Vec<StartReport>> + Send + 'a
    where
        Self: 'a;
    /// The node's wall clock, in milliseconds.
    fn now_ms(&self) -> u64;
    /// The cluster's log, as the node's one door reads its name (`mint_running`, which only the door's callers make).
    fn cluster_log(&self) -> Result<RunningScope, InputError>;
    /// Ends this many milliseconds from now, on the node's clock.
    fn wait(&self, ms: u64) -> Self::Waiting<'_>;
    /// Whether the bucket holds any file of this actor, read-only, as the node's door lists it.
    fn has_files<'a>(&'a self, actor: &'a str) -> Self::Listing<'a>;
    /// Asks this actor this, through the node, as the node asks for its own work.
    fn ask<'a>(&'a self, actor: &'a str, body: Vec<u8>) -> Self::Asking<'a>;
    /// Says what happened, for whoever runs the node.
    fn say(&self, said: &str);
    /// This node's first start: [`asks_of_the_cluster_log`] over this seam, run as this node runs its I/O, so that what
    /// a first start reaches is what this seam does (43-no-issuer reads a first start by what its seam is).
    fn first_start<'a>(&'a self, config: &'a OperatorConfig) -> Self::Starting<'a>;
    /// The node's turns at its apps' pointers begin, for as long as it runs, or why they could not, and then the program
    /// goes no further, as a node that can't keep its pointers serves nothing.
    fn keep_the_pointers(&self) -> Result<(), Self::Failed>;
    /// The node's outside work begins with these, and from now on it hears each commit it confirms, its grants'
    /// following with it; or why it could not.
    fn run_off_handlers(&self, parts: Self::Parts) -> Result<(), Self::Failed>;
}

/// The node's program from its node's start until it answers requests, following each app it was started with whose
/// policy reads a grant, its long-running parts begun with `parts`: what its start said of the operator's configuration,
/// and whether those parts began. A node whose pointer turns could not begin goes no further.
pub async fn node_program<S: ProgramSeam>(
    seam: S,
    config: OperatorConfig,
    followed: Vec<FollowedGrants>,
    parts: S::Parts,
) -> (Vec<StartReport>, Result<(), S::Failed>) {
    if let Err(why) = seam.keep_the_pointers() {
        return (Vec::new(), Err(why));
    }
    let reports = seam.first_start(&config).await;
    for one in &followed {
        if let Some(body) = one.ask() {
            let reply = seam.ask(one.control(), body).await;
            one.heard(reply.as_deref());
        }
    }
    let began = seam.run_off_handlers(parts);
    (reports, began)
}

/// What a node's shell asks before it answers a request (S-POLICY-03, S-POLICY-04), as serve's does, so a request finds
/// its app's grants heard where they can be: the control actor of each app the node was started with that this life has
/// confirmed a commit of, whatever the time, so a node that holds it decides under its own latest commit (DST findings
/// 179), and of each other app it was started with whose grants a machine here has needed and whose time to ask has come;
/// and of each app it found as it ran and has heard nothing from yet, whatever the time; with what to ask each.
pub fn asks_before_a_request<'a>(
    started_with: impl IntoIterator<Item = &'a FollowedGrants>,
    found_unheard: impl IntoIterator<Item = &'a FollowedGrants>,
    now_ms: u64,
) -> Vec<(&'a FollowedGrants, Vec<u8>)> {
    let due = started_with
        .into_iter()
        .filter_map(|one| Some((one, one.before_a_request(now_ms)?)));
    let unheard = found_unheard.into_iter().filter_map(|one| Some((one, one.ask()?)));
    due.chain(unheard).collect()
}

/// What a node asks again on hearing that this actor's log confirmed a commit, once its program runs off its handlers
/// (S-POLICY-03, S-POLICY-04): each of these followings whose control actor that is, with what to ask it, whatever the
/// time, so a grant given after the node's start is decided under from the commit that gave it. Each of them learns that
/// this life of the node holds that control actor or has held it, so its shell asks it before every request from now on:
/// what this asks may still be on its way when a caller who heard the commit answered asks again (DST findings 179).
pub fn asks_on_a_commit<'a>(
    followed: impl IntoIterator<Item = &'a FollowedGrants>,
    actor: &str,
) -> Vec<(&'a FollowedGrants, Vec<u8>)> {
    let of_this_actor = followed.into_iter().filter(|one| one.control() == actor);
    of_this_actor
        .filter_map(|one| {
            one.confirmed_here();
            Some((one, one.ask()?))
        })
        .collect()
}

/// What a cluster's first start asks its log, over a node's seam: what the node asks its log when it boots, which
/// records the issuer the operator named if none is recorded (S-CLUSTER-02), each ask through the log's door, as
/// [`Starting`] says. Each seam's [`ProgramSeam::first_start`] runs this.
pub async fn asks_of_the_cluster_log<S: ProgramSeam>(seam: &S, config: &OperatorConfig) -> Vec<StartReport> {
    let mut starting = Starting::booted_on(config);
    loop {
        let at_ms = seam.now_ms();
        match starting.next(at_ms) {
            None | Some(StartWork::Done) => break,
            Some(StartWork::Wait(ms)) => seam.wait(ms).await,
            Some(StartWork::List) => {
                let listed = seam.has_files(CLUSTER_LOG).await;
                let reply = match starting.listed(seam.cluster_log(), listed, at_ms) {
                    Some(AtTheLog::Ask(ask)) => seam.ask(CLUSTER_LOG, ask).await,
                    Some(AtTheLog::Told(reply)) => Some(reply),
                    Some(AtTheLog::ListingFailed) => {
                        seam.say(&format!("a listing of {CLUSTER_LOG} failed"));
                        None
                    }
                    Some(AtTheLog::Unreadable(why)) => {
                        seam.say(&format!("the cluster's log could not read what a start asked: {why:?}"));
                        None
                    }
                    None => None,
                };
                starting.heard(reply.as_deref(), seam.now_ms());
            }
        }
    }
    starting.starts().reports()
}
