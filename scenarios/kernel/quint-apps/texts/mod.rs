//! The sample apps' texts, each const byte for byte its `.qnt` file, as `checks/49-quint-sample-texts` holds: a
//! scenario takes nothing from the OS at run time, so the text is compiled in, and Quint's own tools read the file.
use super::running::Sample;

mod counter;
mod errands;
mod fuses;
mod messengers;
mod pagers;
mod parcels;
mod registry;
mod shelves;
mod shop;
mod shop_charge;
mod shop_score;
mod tallies;
mod tours;
mod watchers;

/// A carrier's parcels: records, a child type, guards, a timer that arms itself again, intents, a rule on one record
/// and a rule across moves.
pub const PARCELS: Sample = Sample {
    path: "parcels.qnt",
    text: parcels::TEXT,
    modules: &[],
    leaves_its_marked_part: false,
    permits_every_move: false,
};

/// An errand that reaches a desk only by a message, whose end comes back on the path it declares.
pub const ERRANDS: Sample = Sample {
    path: "errands.qnt",
    text: errands::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// A runner and a courier, of two types, each reaching a desk only by a message: one id may name one of each.
pub const MESSENGERS: Sample = Sample {
    path: "messengers.qnt",
    text: messengers::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// The counter `checks/44-admission-no-modes` runs through admission.
pub const COUNTER: Sample = Sample {
    path: "counter.qnt",
    text: counter::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// The app `checks/49-kernel-generic` keeps in the shape a corpus app takes.
pub const REGISTRY: Sample = Sample {
    path: "registry.qnt",
    text: registry::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// The app that uses every form the Temper library lists, with the two modules it names.
pub const SHOP: Sample = Sample {
    path: "shop.qnt",
    text: shop::TEXT,
    modules: &[("score.rs", shop_score::TEXT), ("charge.rs", shop_charge::TEXT)],
    leaves_its_marked_part: false,
    permits_every_move: true,
};

/// Fuses whose first timer's every delivery fails when the second is too far off for a host to set.
pub const FUSES: Sample = Sample {
    path: "fuses.qnt",
    text: fuses::TEXT,
    modules: &[],
    leaves_its_marked_part: false,
    permits_every_move: false,
};

/// Shelves whose guard and rule across moves compare a row whole.
pub const SHELVES: Sample = Sample {
    path: "shelves.qnt",
    text: shelves::TEXT,
    modules: &[],
    leaves_its_marked_part: false,
    permits_every_move: false,
};

/// A count whose rules no search inside its budget reaches the edge of and no proof can show, as each is false.
pub const TALLIES: Sample = Sample {
    path: "tallies.qnt",
    text: tallies::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// Tours whose booking makes a ticket and a pass under the tour's own code, each a record of its own type, and makes its
/// venue only if no venue of that name is there: decision 146's make and make if missing.
pub const TOURS: Sample = Sample {
    path: "tours.qnt",
    text: tours::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// Pagers whose follow-ons depend on the status each move leaves: decision 146's follow-on on the status left.
pub const PAGERS: Sample = Sample {
    path: "pagers.qnt",
    text: pagers::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};

/// Tickets that tell the desk watching them, if one is: a message sent only while an optional Id field holds an Id, to the
/// record that Id names, and left out while it holds none.
pub const WATCHERS: Sample = Sample {
    path: "watchers.qnt",
    text: watchers::TEXT,
    modules: &[],
    leaves_its_marked_part: true,
    permits_every_move: false,
};
