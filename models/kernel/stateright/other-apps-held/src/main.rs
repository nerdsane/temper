//! A message to another app: `messages` has its delivery, `isolation` its walls with no faults, and this joins them (S-WORK-06, S-TENANT-02).

mod model;
mod props;

fn main() {
    small::run::<model::OtherApps>();
}
