use std::collections::{BTreeMap, HashMap};

use crate::structs::{Live, TeamGw};

// Everything FPL sends about one gameweek that statistics need: the live data of every player
// and every league team's picks, keyed by entry_id. Kept as FPL sends it, so a new statistic
// can use any of it.
#[derive(Debug, Clone)]
#[expect(dead_code, reason = "read by statistics in the next commit")]
pub struct Gameweek {
    pub live: Live,
    pub teams_gws: HashMap<u32, TeamGw>,
}

// The finished gameweeks loaded so far, keyed by gameweek number. Gameweeks are added one by
// one after startup, so code using it must not expect every finished gameweek to be there.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub gameweeks: BTreeMap<u32, Gameweek>,
}
