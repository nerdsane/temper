//! The list of actor types a node runs and the values its handlers reach, with the checks a compiler cannot make. The
//! simulator (`temperd-testing`) starts each node from this.
use crate::dispatch::Table;
use crate::{CallError, Deps, Message, Registered};
use prost::Message as _;
use std::{
    any::{Any, type_name},
    collections::{BTreeMap, BTreeSet},
    fmt,
    sync::Arc,
};
use temperd_execution::actor::Shared;
use temperd_messaging::{CALLER_LIMIT, SendError};

/// Why a list of actor types cannot run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// Two actor types declare one name, which is the design's failure F3.
    TwoTypesOneName {
        /// The name.
        name: String,
        /// The two Rust types.
        types: (String, String),
    },
    /// Two items on one actor's list have one name, and one of their handlers could never run.
    TwoItemsOneName {
        /// The actor's name.
        actor: String,
        /// The frame name they share.
        tag: String,
    },
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TwoTypesOneName { name, types } => {
                write!(
                    f,
                    "{} and {} both declare the actor name {name:?}",
                    types.0, types.1
                )
            }
            Self::TwoItemsOneName { actor, tag } => {
                write!(
                    f,
                    "actor {actor:?} has two items on its list named {tag}, so one handler could never run"
                )
            }
        }
    }
}

impl std::error::Error for StartError {}

#[derive(Debug)]
struct Entry {
    rust_type: &'static str,
    state_version: u32,
    tags: Vec<String>,
}

/// Sets up a node.
#[derive(Default)]
pub struct Builder {
    types: Vec<(&'static str, Entry)>,
    table: Option<Table>,
    deps: Deps,
    message_limit: Option<usize>,
}

impl fmt::Debug for Builder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Builder")
            .field("types", &self.types)
            .finish_non_exhaustive()
    }
}

impl Builder {
    /// Add an actor type this node runs.
    #[must_use]
    pub fn register<A: Registered>(mut self) -> Self {
        self.types.push((
            A::NAME,
            Entry {
                rust_type: type_name::<A>(),
                state_version: A::STATE_VERSION,
                tags: A::tags(),
            },
        ));
        self.table.get_or_insert_with(Table::new).register::<A>();
        self
    }
    /// Provide a value handlers reach through `ctx.dep::<T>()`.
    #[must_use]
    pub fn provide<T: Any + Send + Sync>(mut self, value: T) -> Self {
        self.deps.provide(value);
        self
    }
    /// The most bytes one message may hold on this node.
    #[doc(hidden)]
    #[must_use]
    pub const fn message_limit(mut self, limit: usize) -> Self {
        self.message_limit = Some(limit);
        self
    }
    /// The state version of each actor type, which is what the ownership record's check will read.
    #[must_use]
    pub fn state_versions(&self) -> BTreeMap<&'static str, u32> {
        self.types
            .iter()
            .map(|(name, entry)| (*name, entry.state_version))
            .collect()
    }
    /// The checks a start makes. A compiler sees one list at a time and cannot see these.
    ///
    /// # Errors
    /// Two actor types declare one name, or two items on one list have one name.
    pub fn check(&self) -> Result<(), StartError> {
        let mut names: BTreeMap<&str, &str> = BTreeMap::new();
        for (name, entry) in &self.types {
            if let Some(first) = names.insert(name, entry.rust_type) {
                return Err(StartError::TwoTypesOneName {
                    name: (*name).to_owned(),
                    types: (first.to_owned(), entry.rust_type.to_owned()),
                });
            }
            let mut tags = BTreeSet::new();
            for tag in &entry.tags {
                if !tags.insert(tag) {
                    return Err(StartError::TwoItemsOneName {
                        actor: (*name).to_owned(),
                        tag: tag.clone(),
                    });
                }
            }
        }
        Ok(())
    }
    /// What every context on a node reaches: the values the author provided, with the table of actor types among them. A
    /// harness that runs `Dispatch` starts from this.
    ///
    /// # Errors
    /// A check failed.
    #[doc(hidden)]
    pub fn into_shared(mut self) -> Result<Shared, StartError> {
        self.check()?;
        let mut table = self.table.take().unwrap_or_else(Table::new);
        if let Some(limit) = self.message_limit {
            table.set_message_limit(limit);
        }
        let table = Arc::new(table);
        let mut deps = std::mem::take(&mut self.deps);
        deps.provide_arc(table);
        Ok(Arc::new(deps))
    }
}

/// What application code hears of how a call ended, in a harness that runs its own nodes.
///
/// # Errors
/// The call did not end with a reply of its type.
#[doc(hidden)]
pub fn read_ending<M: Message>(ended: Result<Vec<u8>, SendError>) -> Result<M::Reply, CallError> {
    match ended {
        Ok(reply) => {
            M::Reply::decode(reply.as_slice()).map_err(|e| CallError::BadReply(e.to_string()))
        }
        Err(SendError::Unknown(why)) if why == CALLER_LIMIT => Err(CallError::TimedOut),
        Err(error) => Err(error.into()),
    }
}
