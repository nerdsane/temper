//! A follow-on that depends on the status its move leaves: one pager's moves, follow-ons, timer, a holder's death and
//! copies (decision 146, S-WORK-01, S-WORK-05, S-COMMIT-05).

mod model;
mod props;

fn main() {
    small::run::<model::StatusLeft>();
}
