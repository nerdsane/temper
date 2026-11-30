//! R-13, D29-2a, and E-4 with a finite WINDOW, which no model had run (3.1, 3.2). A call's key is a
//! digest of the move's actor, its key, its position and the step. So one client key used by two
//! actors, or committed again by one actor after its window, gives calls with keys of their own.
//! Removed: the key is a digest of the client key and the step alone.

use stateright::{Model, Property};

pub struct Race {
    pub rule: bool,
}

/// (actor, client key, position) with the rule; with it removed only the client key counts.
pub type Key = (u8, u8, u8);

#[derive(Clone, Debug, Default, Hash, PartialEq)]
pub struct State {
    next_position: [u8; 2],
    committed_on: [u8; 2],
    keys: Vec<Key>,
    window_passed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    CommitCall { actor: u8 },
    WindowPasses,
}

const CLIENT_KEY: u8 = 1;

impl Model for Race {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State::default()]
    }

    fn actions(&self, _: &State, out: &mut Vec<Step>) {
        out.extend([Step::CommitCall { actor: 0 }, Step::CommitCall { actor: 1 }, Step::WindowPasses]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::WindowPasses if !s.window_passed => t.window_passed = true,
            Step::CommitCall { actor } => {
                let actor_index = actor as usize;
                let key_is_unexpired = s.committed_on[actor_index] > 0 && !s.window_passed; // G-DEDUP
                if key_is_unexpired || s.committed_on[actor_index] >= 2 { return None; }
                let key = if self.rule { (actor, CLIENT_KEY, s.next_position[actor_index]) } else { (0, CLIENT_KEY, 0) };
                t.keys.push(key);
                t.next_position[actor_index] += 1;
                t.committed_on[actor_index] += 1;
            }
            _ => return None,
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("two_committed_calls_never_share_a_key", |_, s: &State| {
                s.keys.iter().enumerate().all(|(index, key)| !s.keys[..index].contains(key))
            }),
            Property::sometimes("one_actor_commits_a_key_again_after_its_window", |_, s: &State| s.committed_on.contains(&2)),
            Property::sometimes("two_actors_commit_one_client_key", |_, s: &State| s.committed_on[0] >= 1 && s.committed_on[1] >= 1),
        ]
    }
}
