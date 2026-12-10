//! What admission's proof of follow-ons has to keep (S-AUTH-06): over every small bundle of its shape, what it admits never strands a record.
//! `permitted-follow-ons` with the authorizer at fire read, a stuck record read by its shape, and an owner's grant taken back too.

mod model;
mod props;

fn main() {
    small::run::<model::PermittedFollowOns>();
}
