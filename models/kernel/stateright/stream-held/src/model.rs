//! Two actors commit. The index actor's holder streams their commits to one caller, whose grant a control actor can take away, with the
//! barrier's answer once the one node has adopted that. The stream can break when its holder changes, and the caller can come back with
//! a position or with none. Beside it one wait, one history walk and one streamed call's previews. Each is decided when it goes out.
//!
//! stream-held: ../stream with what the second plant round (../plant-round-2, its S-1 to S-3) found it doesn't read. An item the
//! holder hands over goes on the wire and reaches the client only at `Receive`, so a break loses what was on its way, and the
//! position a client names when it comes back is the last it got, which can lag the holder's cursor. `delivered` is what reached
//! the client; `refused` is a ghost of each item the egress adapter refused at delivery, set where it refuses. A wait's answer is read against
//! what the log has confirmed, and a preview against its call's end.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item {
    pub actor: u8,
    pub position: u8,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Client {
    /// Connected, having seen up to these positions.
    Open,
    /// The stream broke.
    Broken,
    /// Told that it has no position the holder can name, so it reads the list again.
    ToldToReadAgain,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// Each actor's commits so far, and how many are confirmed.
    pub commits: Vec<u8>,
    pub confirmed: Vec<u8>,
    /// What the holder has of each actor's commits, in its log order, from its feeds.
    pub fed: Vec<u8>,
    /// What reached the client, in the order it came.
    pub delivered: Vec<Item>,
    /// How far the holder has handed over, per actor: its cursor.
    pub seen: Vec<u8>,
    /// What the holder handed over and the client hasn't got yet, in order. A break loses it.
    pub wire: Vec<Item>,
    /// The position the client can name, per actor: one past the last item of that actor it got. It lags `seen` by what is on
    /// the wire, by what the egress adapter refused since, and by what a break lost.
    pub got: Vec<u8>,
    /// Ghost (S-1): each item the egress adapter refused at delivery, set where it refuses.
    pub refused: Vec<Item>,
    /// Ghost: a break found an item on the wire.
    pub lost_at_a_break: bool,
    pub client: Client,
    pub grant_taken: bool,
    pub adopted: bool,
    pub answered: bool,
    /// Decided when the stream opened, which only a stream with the rule gone goes by.
    pub decided_at_open: bool,
    pub holder_changes: u8,
    /// A wait on actor 0, answered at this position.
    pub wait_answer: Option<(u8, bool)>,
    /// A history walk: where its cursor is and where its last decision was made.
    pub page_cursor: u8,
    pub pages: Vec<(u8, u8)>,
    /// A streamed call: whether it runs, what previews have gone, and whether its holder can still reply.
    pub call_live: bool,
    pub holder_can_reply: bool,
    pub previews: u8,
    pub preview_commits: u8,
    /// Ghost (S-3): a preview was relayed while its call had ended, set where a preview leaves.
    pub preview_after_the_end: bool,
    /// Ghost: an item or a preview left after the revocation was answered, or one that the holder had no way to reply for.
    pub item_after_the_answer: bool,
    pub preview_after_the_answer: bool,
    pub preview_with_no_holder: bool,
    pub page_past_its_decision: bool,
    pub page_after_the_answer: bool,
    pub told_nothing_of_a_gap: bool,
    pub wait_decided_elsewhere: bool,
    pub unconfirmed_delivered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Commit(u8),
    Confirm(u8),
    Feed(u8),
    Deliver(u8),
    Receive,
    TakeGrant,
    Adopt,
    Answer,
    BreakTheStream,
    ReconnectWithAPosition,
    ReconnectWithNone,
    AnswerTheWait,
    NextPage,
    StartCall,
    Relay,
    LoseTheHolder,
    EndCall,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub actors: u8,
    pub commits: u8,
    pub holder_changes: u8,
    pub revocations: bool,
    pub previews: u8,
    pub pages: u8,
}

#[derive(Clone, Debug)]
pub struct Stream {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "an_item_is_decided_at_delivery",
        entry: "S-READ-06",
        says: "each item is decided for its record when it is delivered, not when the stream opened",
        breaks: &["no_item_leaves_after_an_answered_revocation"],
        size: "default",
    },
    Rule {
        name: "a_change_waits_for_what_delivers",
        entry: "S-READ-06, S-POLICY-04",
        says: "a revocation is answered once the delivering node has adopted it",
        breaks: &["no_item_leaves_after_an_answered_revocation"],
        size: "default",
    },
    Rule {
        name: "items_go_in_each_actors_log_order",
        entry: "S-READ-06",
        says: "one actor's items come in its log order",
        breaks: &["each_actors_items_come_in_its_log_order"],
        size: "default",
    },
    Rule {
        name: "only_what_is_confirmed_is_fed",
        entry: "S-LOG-02",
        says: "a commit reaches a stream only once it is confirmed",
        breaks: &["no_item_is_delivered_before_it_is_confirmed"],
        size: "default",
    },
    Rule {
        name: "a_reconnect_with_no_position_is_told",
        entry: "S-READ-06",
        says: "a client that comes back with no position it can name is told to read the list again, and is not given the stream as if nothing was missed",
        breaks: &["every_confirmed_item_reached_the_client_or_was_refused"],
        size: "reconnect",
    },
    Rule {
        name: "a_reconnect_with_a_position_resumes_from_it",
        entry: "S-READ-06",
        says: "a client that names a position hears everything after it; without it, the holder resumes from its own cursor",
        breaks: &["every_confirmed_item_reached_the_client_or_was_refused"],
        size: "reconnect",
    },
    Rule {
        name: "a_wait_is_decided_at_the_position_it_returns",
        entry: "S-READ-06",
        says: "a wait's answer is decided at the position it returns",
        breaks: &["a_wait_answers_only_what_may_be_read_at_its_position"],
        size: "default",
    },
    Rule {
        name: "a_page_stops_at_its_decision",
        entry: "S-READ-05",
        says: "a page holds only moves up to the position its read decision was made at",
        breaks: &["no_page_runs_past_its_decision"],
        size: "pages",
    },
    Rule {
        name: "each_page_is_decided_again",
        entry: "S-READ-05",
        says: "the next page is decided again, so a caller who lost access reads no further",
        breaks: &["no_page_goes_out_after_an_answered_revocation"],
        size: "pages",
    },
    Rule {
        name: "a_preview_is_decided_at_delivery",
        entry: "S-DOOR-13, S-READ-06",
        says: "a preview is decided as any item is",
        breaks: &["no_preview_leaves_after_an_answered_revocation"],
        size: "preview",
    },
    Rule {
        name: "a_node_stops_relaying_once_it_cannot_reply",
        entry: "S-DOOR-13",
        says: "a node stops relaying once it can no longer reply for that actor",
        breaks: &["no_preview_leaves_from_a_node_that_cannot_reply"],
        size: "preview",
    },
    Rule {
        name: "nothing_is_journaled_per_chunk",
        entry: "S-DOOR-13",
        says: "a preview commits nothing, so a stream's commits don't grow with its length",
        breaks: &["a_preview_commits_nothing"],
        size: "preview",
    },
];

impl Stream {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// What the egress adapter says of the caller's read, on what the delivering node has adopted.
    fn policy_allows(&self, s: &State) -> bool {
        if self.has("an_item_is_decided_at_delivery") { !s.adopted } else { s.decided_at_open }
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| {
                !matches!(
                    step,
                    Step::Commit(_) | Step::TakeGrant | Step::BreakTheStream | Step::StartCall | Step::Relay | Step::LoseTheHolder | Step::EndCall | Step::NextPage | Step::AnswerTheWait
                )
            })
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for Stream {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let actors = self.size.actors as usize;
        vec![State {
            commits: vec![0; actors],
            confirmed: vec![0; actors],
            fed: vec![0; actors],
            delivered: vec![],
            seen: vec![0; actors],
            wire: vec![],
            got: vec![0; actors],
            refused: vec![],
            lost_at_a_break: false,
            client: Client::Open,
            grant_taken: false,
            adopted: false,
            answered: false,
            decided_at_open: true,
            holder_changes: 0,
            wait_answer: None,
            page_cursor: 0,
            pages: vec![],
            call_live: false,
            holder_can_reply: true,
            previews: 0,
            preview_commits: 0,
            preview_after_the_end: false,
            item_after_the_answer: false,
            preview_after_the_answer: false,
            preview_with_no_holder: false,
            page_past_its_decision: false,
            page_after_the_answer: false,
            told_nothing_of_a_gap: false,
            wait_decided_elsewhere: false,
            unconfirmed_delivered: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        for actor in 0..self.size.actors {
            steps.extend([Step::Commit(actor), Step::Confirm(actor), Step::Feed(actor), Step::Deliver(actor)]);
        }
        steps.push(Step::Receive);
        if self.size.revocations {
            steps.extend([Step::TakeGrant, Step::Adopt, Step::Answer]);
        }
        if self.size.holder_changes > 0 {
            steps.extend([Step::BreakTheStream, Step::ReconnectWithAPosition, Step::ReconnectWithNone]);
        }
        steps.push(Step::AnswerTheWait);
        if self.size.pages > 0 {
            steps.push(Step::NextPage);
        }
        if self.size.previews > 0 {
            steps.extend([Step::StartCall, Step::Relay, Step::LoseTheHolder, Step::EndCall]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Commit(actor) => {
                if s.commits[actor as usize] >= self.size.commits {
                    return None;
                }
                next.commits[actor as usize] += 1;
            }
            Step::Confirm(actor) => {
                if s.confirmed[actor as usize] >= s.commits[actor as usize] {
                    return None;
                }
                next.confirmed[actor as usize] += 1;
            }
            Step::Feed(actor) => {
                let source = if self.has("only_what_is_confirmed_is_fed") { s.confirmed[actor as usize] } else { s.commits[actor as usize] };
                if s.fed[actor as usize] >= source {
                    return None;
                }
                next.fed[actor as usize] += 1;
            }
            // The holder sends the client its next item of this actor, if the egress adapter lets it.
            Step::Deliver(actor) => {
                if s.client != Client::Open {
                    return None;
                }
                let i = actor as usize;
                if s.seen[i] >= s.fed[i] {
                    return None;
                }
                let position = if self.has("items_go_in_each_actors_log_order") {
                    s.seen[i]
                } else {
                    // Whichever it finds first: the newest it hasn't sent.
                    (0..s.fed[i]).rev().find(|p| !s.delivered.contains(&Item { actor, position: *p })).unwrap_or(s.seen[i])
                };
                next.seen[i] = s.seen[i] + 1;
                if self.policy_allows(s) {
                    next.wire.push(Item { actor, position });
                    next.item_after_the_answer |= s.answered;
                    next.unconfirmed_delivered |= position >= s.confirmed[i];
                } else if !s.refused.contains(&Item { actor, position }) {
                    next.refused.push(Item { actor, position });
                    next.refused.sort();
                }
            }
            // The client gets the next item on the wire.
            Step::Receive => {
                if s.client != Client::Open || s.wire.is_empty() {
                    return None;
                }
                let item = next.wire.remove(0);
                next.delivered.push(item);
                next.got[item.actor as usize] = item.position + 1;
            }
            Step::TakeGrant => {
                if s.grant_taken {
                    return None;
                }
                next.grant_taken = true;
            }
            Step::Adopt => {
                if !s.grant_taken || s.adopted {
                    return None;
                }
                next.adopted = true;
            }
            Step::Answer => {
                if !s.grant_taken || s.answered || (!s.adopted && self.has("a_change_waits_for_what_delivers")) {
                    return None;
                }
                next.answered = true;
            }
            Step::BreakTheStream => {
                if s.client != Client::Open || s.holder_changes >= self.size.holder_changes {
                    return None;
                }
                next.client = Client::Broken;
                next.holder_changes += 1;
                next.lost_at_a_break |= !s.wire.is_empty();
                next.wire.clear();
            }
            Step::ReconnectWithAPosition => {
                if s.client != Client::Broken {
                    return None;
                }
                next.client = Client::Open;
                if self.has("a_reconnect_with_a_position_resumes_from_it") {
                    // The holder goes on from the position the client names, the last it got, so what a break lost goes again,
                    // decided again at its delivery.
                    next.seen = s.got.clone();
                }
                // Without the rule the holder goes on from its own cursor, and what was on the wire at the break is gone with no
                // word. No ghost is set here: what the client got is read against what was confirmed.
            }
            Step::ReconnectWithNone => {
                if s.client != Client::Broken {
                    return None;
                }
                if self.has("a_reconnect_with_no_position_is_told") {
                    next.client = Client::ToldToReadAgain;
                } else {
                    next.client = Client::Open;
                    next.told_nothing_of_a_gap |= (0..s.seen.len()).any(|i| s.seen[i] < s.fed[i]);
                    next.seen = s.fed.clone();
                }
            }
            // A wait on actor 0 returns where its log has come to, decided there.
            Step::AnswerTheWait => {
                if s.wait_answer.is_some() || s.confirmed[0] == 0 {
                    return None;
                }
                let allowed = self.policy_allows(s) || !self.has("a_wait_is_decided_at_the_position_it_returns");
                next.wait_answer = Some((s.confirmed[0], allowed));
                next.wait_decided_elsewhere |= allowed && s.adopted && !self.policy_allows(s);
            }
            // The next page of actor 0's history, decided now at the position it reads to. A page is at most one move here.
            Step::NextPage => {
                if s.pages.len() >= self.size.pages as usize {
                    return None;
                }
                let decided_at = s.confirmed[0];
                let allowed = self.policy_allows(s) || !self.has("each_page_is_decided_again");
                if !allowed {
                    return None;
                }
                next.page_after_the_answer |= s.answered;
                let reaches = if self.has("a_page_stops_at_its_decision") { decided_at } else { s.commits[0] };
                if s.page_cursor >= reaches {
                    return None;
                }
                next.pages.push((s.page_cursor, decided_at));
                next.page_past_its_decision |= s.page_cursor >= decided_at;
                next.page_cursor += 1;
            }
            Step::StartCall => {
                if s.call_live {
                    return None;
                }
                next.call_live = true;
            }
            Step::Relay => {
                if !s.call_live || s.previews >= self.size.previews {
                    return None;
                }
                if !s.holder_can_reply && self.has("a_node_stops_relaying_once_it_cannot_reply") {
                    return None;
                }
                let allowed = if self.has("a_preview_is_decided_at_delivery") { !s.adopted } else { true };
                next.previews += 1;
                next.preview_after_the_end |= !s.call_live;
                if allowed {
                    next.preview_after_the_answer |= s.answered;
                    next.preview_with_no_holder |= !s.holder_can_reply;
                }
                if !self.has("nothing_is_journaled_per_chunk") {
                    next.preview_commits += 1;
                }
            }
            Step::LoseTheHolder => {
                if !s.holder_can_reply {
                    return None;
                }
                next.holder_can_reply = false;
            }
            Step::EndCall => {
                if !s.call_live {
                    return None;
                }
                next.call_live = false;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Stream {
    fn title() -> &'static str {
        "stream-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), actors: 2, commits: 1, holder_changes: 0, revocations: true, previews: 0, pages: 0 };
        let mut chosen = match size {
            "default" => Size { commits: 2, ..base },
            "reconnect" => Size { actors: 1, commits: 2, holder_changes: 1, revocations: false, ..base },
            "pages" => Size { actors: 1, commits: 2, pages: 2, ..base },
            "preview" => Size { actors: 1, commits: 0, previews: 2, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "ACTORS" => chosen.actors = number,
                "COMMITS" => chosen.commits = number,
                "HOLDER_CHANGES" => chosen.holder_changes = number,
                "PREVIEWS" => chosen.previews = number,
                "PAGES" => chosen.pages = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one caller, size {} (ACTORS {}, COMMITS {}, HOLDER_CHANGES {}, REVOCATIONS {}, PREVIEWS {}, PAGES {}){}",
            c.name,
            c.actors,
            c.commits,
            c.holder_changes,
            c.revocations,
            c.previews,
            c.pages,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
