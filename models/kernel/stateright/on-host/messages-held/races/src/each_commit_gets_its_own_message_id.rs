//! F-M4, R-13, 3.2, M-3: a message's id digests the sending actor and the commit's position as well
//! as the commit's key. A key can commit again after its window, and that is a new message.
//! Removed: the id is the key's alone, so the second message meets the first one's index entry, is
//! never decided, and its sender journals a second outcome of one id.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

const KEY: u8 = 0;

/// A message's id: the commit's key and its position, or with the rule removed the key alone.
type Id = (u8, u8);

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    commits: u8,
    key_expired: bool,
    decided: Vec<Id>,
    journaled: [bool; 2],
    outcomes: Vec<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    CommitTheKey,
    TheKeysWindowPasses,
    /// The receiver takes a copy of this commit's message, and answers it.
    ReceiveAndAnswer(u8),
    /// The sender journals this commit's outcome.
    JournalOutcome(u8),
}

impl Race {
    fn id_of_commit(&self, position: u8) -> Id {
        if self.rule { (KEY, position) } else { (KEY, 0) }
    }
}

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::CommitTheKey, Step::TheKeysWindowPasses]);
        for position in 0..2 {
            out.extend([Step::ReceiveAndAnswer(position), Step::JournalOutcome(position)]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::CommitTheKey if s.commits == 0 || (s.commits == 1 && s.key_expired) => t.commits += 1,
            Step::TheKeysWindowPasses if s.commits == 1 && !s.key_expired => t.key_expired = true,
            Step::ReceiveAndAnswer(position) if position < s.commits && !s.decided.contains(&self.id_of_commit(position)) => {
                t.decided.push(self.id_of_commit(position));
            }
            // an answer exists once the id is decided; the sender journals it for this commit
            Step::JournalOutcome(position) if position < s.commits && !s.journaled[position as usize] && s.decided.contains(&self.id_of_commit(position)) => {
                t.journaled[position as usize] = true;
                t.outcomes.push(self.id_of_commit(position));
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("each_message_has_at_most_one_outcome", |_, s: &State| {
                s.outcomes.iter().enumerate().all(|(i, id)| !s.outcomes[..i].contains(id))
            }),
            Property::sometimes("a_key_commits_again_and_its_new_message_is_decided", |_, s: &State| s.commits == 2 && s.decided.len() == 2),
        ]
    }
}
