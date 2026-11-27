//! Draws (S-READ-10, docs/design/sim-anywhere.md section 7): a value of a move's input, or its `at_ms`, filled from the
//! run's seed before the move runs, so randomness enters a simulated move only where it enters a real one, as its input.
//! The generator is fixed and named in the answer: the n-th draw of a run is the first eight bytes of the sha256 of its
//! seed and n, each as eight bytes big-endian, read as a number. A run draws its moves in the order the request names
//! them, each move's `at_ms` before its input, and an input's values in the order they are written.

use temper_ir::errors::NotSimulable;
use temper_ir::hash::sha256;
use temper_ir::json::Json;
use temper_ir::limits::DepthLeft;
use temper_ir::values::Int;

/// The generator's name, as the answer gives it.
pub const GENERATOR: &str = "sha256-counter-v1";

/// One run's draws: its seed and how many it has drawn.
pub struct Draws {
    seed: u64,
    drawn: u64,
}

fn integer(json: &Json) -> Option<i128> {
    match json {
        Json::Number(number) => number.to_decimal().parse().ok(),
        Json::Null | Json::Bool(_) | Json::Text(_) | Json::Array(_) | Json::Object(_) => None,
    }
}

/// The one member of an object that has only that member.
fn only<'j>(json: &'j Json, key: &str) -> Option<&'j Json> {
    match json {
        Json::Object(fields) => match fields.as_slice() {
            [(name, value)] if name == key => Some(value),
            [] | [_] | [_, _, ..] => None,
        },
        Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) | Json::Array(_) => None,
    }
}

impl Draws {
    #[must_use]
    pub const fn of(seed: u64) -> Self {
        Self { seed, drawn: 0 }
    }

    fn next(&mut self) -> u64 {
        let mut fed = self.seed.to_be_bytes().to_vec();
        fed.extend_from_slice(&self.drawn.to_be_bytes());
        self.drawn = self.drawn.saturating_add(1);
        let hash = sha256(&fed);
        u64::from_be_bytes(hash.0.first_chunk().copied().unwrap_or_default())
    }

    /// This value with each draw in it filled, and each `{"literal": ...}` taken as what it holds; or why a draw in it
    /// is no draw.
    pub fn fill(&mut self, json: &Json, depth: DepthLeft) -> Result<Json, NotSimulable> {
        let below = depth.deeper().map_err(|_| "a value nests too deep".to_owned())?;
        if let Some(held) = only(json, "literal") {
            return Ok(held.clone());
        }
        if let Some(draw) = only(json, "draw") {
            return self.draw(draw);
        }
        match json {
            Json::Object(fields) => {
                let mut filled = Vec::new();
                for (name, value) in fields {
                    filled.push((name.clone(), self.fill(value, below.child())?));
                }
                Ok(Json::Object(filled))
            }
            Json::Array(values) => values
                .iter()
                .map(|value| self.fill(value, below.child()))
                .collect::<Result<Vec<_>, _>>()
                .map(Json::Array),
            Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) => Ok(json.clone()),
        }
    }

    fn draw(&mut self, draw: &Json) -> Result<Json, NotSimulable> {
        if *draw == Json::Text("seed".to_owned()) {
            return Ok(Json::Number(Int::from_i128(i128::from(self.seed))));
        }
        if let Some(ends) = only(draw, "int") {
            let Json::Array(ends) = ends else {
                return Err("an int draw names its ends as [lo, hi]".into());
            };
            let [lo, hi] = ends.as_slice() else {
                return Err("an int draw names its ends as [lo, hi]".into());
            };
            let (Some(lo), Some(hi)) = (integer(lo), integer(hi)) else {
                return Err("an int draw's ends are whole numbers".into());
            };
            let choices = hi
                .checked_sub(lo)
                .and_then(|less| less.checked_add(1))
                .and_then(|choices| u128::try_from(choices).ok())
                .filter(|choices| *choices > 0)
                .ok_or_else(|| "an int draw's lo is at most its hi".to_owned())?;
            let picked = u128::from(self.next())
                .checked_rem(choices)
                .and_then(|picked| i128::try_from(picked).ok())
                .and_then(|picked| lo.checked_add(picked))
                .ok_or_else(|| "an int draw's ends are too far apart".to_owned())?;
            return Ok(Json::Number(Int::from_i128(picked)));
        }
        if let Some(values) = only(draw, "one_of") {
            let Json::Array(values) = values else {
                return Err("a one_of draw lists its values".into());
            };
            let count = u64::try_from(values.len()).unwrap_or(u64::MAX);
            let at = self
                .next()
                .checked_rem(count)
                .and_then(|at| usize::try_from(at).ok())
                .and_then(|at| values.get(at))
                .ok_or_else(|| "a one_of draw lists at least one value".to_owned())?;
            return Ok(at.clone());
        }
        Err("a draw is \"seed\", {\"int\": [lo, hi]} or {\"one_of\": [...]}".into())
    }
}
