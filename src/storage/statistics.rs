use serde::{Deserialize, Serialize};

// The JSON contract of /statistics with the frontend. Each statistic has the same shape, so
// the frontend can show a new one without changes.
#[derive(Serialize, Deserialize, Debug)]
pub struct Statistics {
    // The gameweeks counted, in order. A finished gameweek still being loaded after a restart
    // is missing, and the current gameweek is included.
    pub gameweeks: Vec<u32>,

    pub statistics: Vec<Statistic>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Statistic {
    // Stays the same if the name changes, such as "yellow_cards"
    pub id: String,

    // The name shown in the GUI, such as "Yellow cards"
    pub name: String,

    // Every league team, highest value first
    pub teams: Vec<StatisticTeam>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct StatisticTeam {
    // The entry_id of the team, the same as team_code in the league table
    pub team_code: u32,

    pub team_name: String,

    pub value: i32,
}
