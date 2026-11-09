//! The platform logs: a pair claimed across tenants, a rotation decided after its barrier, ids that never come back, a vault's compare-and-set,
//! and a cluster's one first start (S-LOG-11, S-AUTH-02, S-TENANT-09, S-DOOR-03, S-CLUSTER-02).

mod model;
mod props;

fn main() {
    small::run::<model::Platform>();
}
