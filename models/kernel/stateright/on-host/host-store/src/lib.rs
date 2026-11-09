//! What the log and timers models share of the host: the store (protocol 3.3), its areas and
//! `restore(a)` (4.9), a write on its way (3.5), and a node's role. `R` is the model's own record.
//! Each step stays in its model, since each reads and writes that model's own state.

pub type Node = u8;
pub type Epoch = u8;
pub type Key = u8;
/// A write's place in its epoch's area. The `Snap` fills spot 0.
pub type Spot = u8;

/// What makes a stored record the write a part carries, for the reply gate.
pub trait Written: Copy {
    fn is_same_write(&self, other: &Self) -> bool;
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Body<R> {
    /// The new owner's first record, carrying the list it restored (4.9).
    Snap(Vec<R>),
    Write(R),
}

/// One write on its way to the store (3.5's `Append`, one part per append).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Part<R> {
    pub epoch: Epoch,
    pub spot: Spot,
    pub body: Body<R>,
}

/// `store.area[a][e]`: what one epoch's owner has stored.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Area<R> {
    pub snap: Option<Vec<R>>,
    pub writes: Vec<R>,
}

impl<R> Default for Area<R> {
    fn default() -> Self {
        Area { snap: None, writes: vec![] }
    }
}

impl<R> Area<R> {
    pub fn len(&self) -> usize {
        self.snap.is_some() as usize + self.writes.len()
    }
}

/// The store (3.3). The epoch record is one conditional write; the areas take any epoch's write.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Store<R> {
    pub epoch: Epoch,
    pub owner: Option<Node>,
    pub areas: Vec<Area<R>>,
}

impl<R: Written + PartialEq> Store<R> {
    /// `restore(a)` (4.9): the list in the `Snap` that starts the highest epoch's area that
    /// starts with one, followed by the rest of that area.
    pub fn restore(&self) -> Vec<R> {
        for area in self.areas.iter().rev() {
            if let Some(list) = &area.snap {
                return list.iter().chain(&area.writes).copied().collect();
            }
        }
        vec![]
    }

    pub fn a_later_snap_is_stored(&self, epoch: Epoch) -> bool {
        self.areas[epoch as usize + 1..].iter().any(|area| area.snap.is_some())
    }

    pub fn holds(&self, part: &Part<R>) -> bool {
        let area = &self.areas[part.epoch as usize];
        match &part.body {
            Body::Snap(list) => area.snap.as_ref() == Some(list),
            Body::Write(written) => area.writes.get(part.spot as usize - 1).is_some_and(|stored| stored.is_same_write(written)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Follower,
    Recovering,
    Holder,
}
