//@ compile-flags: --crate-type=lib -Dstructure_harness_reach
//@ rustc-env: CARGO_PKG_NAME=temper-scenarios
//@ aux-build: ../auxiliary/temper_sim.rs
//
// The simulator's path is listed, and the harness value it hands out is not: what a
// scenario holds counts, whatever it does with it.
pub fn a_field() -> u8 {
    temper_sim::hand().nodes
    //~^ ERROR: reaches `temperd_dst::Handle`
}

pub fn a_function_pointer_in_a_field() {
    (temper_sim::hand().run)()
    //~^ ERROR: reaches `temperd_dst::Handle`
}

pub fn a_function_pointer_from_the_simulator() {
    temper_sim::RUN(&temper_sim::hand())
    //~^ ERROR: reaches `temperd_dst::Handle`
}

pub fn a_trait_of_the_standard_library() -> Option<u8> {
    temper_sim::hand().clone().next()
    //~^ ERROR: reaches `temperd_dst::Handle`
}

pub fn an_operator() -> u8 {
    temper_sim::hand() + 1
    //~^ ERROR: reaches `temperd_dst::Handle`
}

pub fn a_for_loop() {
    for _ in temper_sim::hand() {}
    //~^ ERROR: reaches `temperd_dst::Handle`
}

pub fn an_alias_in_a_literal() -> temper_sim::Mine {
//~^ ERROR: reaches `temperd_dst::Handle`
//~| ERROR: reaches `temperd_dst::Handle`
    temper_sim::Mine { nodes: 1, run: || {} }
    //~^ ERROR: reaches `temperd_dst::Handle`
}

pub fn an_alias_in_a_signature(_: &temper_sim::Mine) {}
//~^ ERROR: reaches `temperd_dst::Handle`
//~| ERROR: reaches `temperd_dst::Handle`

pub fn an_alias_under_a_generic() -> Vec<temper_sim::Mine> {
//~^ ERROR: reaches `temperd_dst::Handle`
//~| ERROR: reaches `temperd_dst::Handle`
    Vec::new()
}
