//! What admission's proof of follow-ons has to keep (S-AUTH-06): over every small bundle of its shape, what it admits never strands a record.

mod model;
mod props;

fn main() {
    small::run::<model::PermittedFollowOns>();
}
