//! The key of S-VERIFY-05's fixture, as text for the reason `fixture_app.rs` gives: data written by hand.
pub const KEY: &str = r#"# What the fixture's fixed list must come to, written by hand: no tool produced this. One request a line, in order, on one
# new record: its action, its input (`-` for none), and `refused`, or `applied` with the next record's phase, count, flag and
# items. `by=x` is a text where a number belongs. `explode` is no action of the app.
decrement by=1 refused
create start=4 refused
create start=0 applied Open 0 false []
create start=1 refused
increment by=2 applied Open 2 false []
increment by=1 applied Open 3 false []
increment by=1 refused
increment by=x refused
decrement by=3 applied Open 0 false []
decrement by=2 applied Open -2 false []
decrement by=1 refused
toggle - applied Open -2 true []
push item=5 applied Open -2 true [5]
push item=6 applied Open -2 true [5,6]
push item=7 refused
toggle - applied Open -2 false [5,6]
close - applied Closed -2 false [5,6]
close - refused
toggle - refused
increment by=1 refused
push item=7 refused
reset - applied Open 0 false []
reset - refused
explode - refused
"#;
