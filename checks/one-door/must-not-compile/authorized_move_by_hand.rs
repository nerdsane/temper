//! A move let through with no door: only `through_the_door` makes one (S-AUTH-04).
use temper_step::Moved;
use temper_step::authorized::AuthorizedMove;

pub fn by_hand(moved: Moved) -> AuthorizedMove {
    AuthorizedMove {
        moved,
        position: 0,
        each: Vec::new(),
    }
}
