use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Live {
    // Keyed by player id. JSON object keys are strings, and serde reads them as numbers.
    pub elements: HashMap<u32, Element>,
    pub fixtures: Vec<Fixture>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Element {
    // One per fixture the player has this gameweek
    pub explain: Vec<Explain>,
    pub stats: Stats,
}

impl Element {
    // The player's point sources in one fixture
    pub fn points_in(&self, fixture_id: u32) -> &[Point] {
        self.explain
            .iter()
            .find(|fixture| fixture.1 == fixture_id)
            .map_or(&[], |fixture| &fixture.0)
    }

    // The ids of the player's fixtures this gameweek
    pub fn fixture_ids(&self) -> Vec<u32> {
        self.explain.iter().map(|fixture| fixture.1).collect()
    }
}

// A player's point sources in one fixture, and the fixture id. FPL sends it as a two-item
// array, [[point sources...], fixture id], which serde reads straight into this tuple struct.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Explain(pub Vec<Point>, pub u32);

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Point {
    pub name: String,
    pub points: i32,
    pub value: i32,
    pub stat: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Stats {
    pub minutes: i32,
    pub goals_scored: Option<i32>,
    pub assists: Option<i32>,
    pub expected_goals: Option<f64>,
    pub expected_assists: Option<f64>,
    pub clean_sheets: Option<i32>,
    pub goals_conceded: Option<i32>,
    pub own_goals: Option<i32>,
    pub penalties_saved: Option<i32>,
    pub penalties_missed: Option<i32>,
    pub yellow_cards: Option<i32>,
    pub red_cards: Option<i32>,
    pub saves: Option<i32>,
    pub bonus: Option<i32>,
    pub bps: i32,
    pub influence: Option<f64>,
    pub creativity: Option<f64>,
    pub threat: Option<f64>,
    pub ict_index: Option<f64>,
    pub total_points: i32,
    pub in_dreamteam: Option<bool>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Fixture {
    pub id: u32,
    pub started: bool,
    pub stats: Vec<FixtureStats>,
    pub code: Option<u32>,
    pub finished: bool,
    pub finished_provisional: bool,
    pub kickoff_time: Option<String>,
    pub minutes: i32,
    pub provisional_start_time: Option<bool>,
    pub team_a_score: Option<i32>,
    pub team_h_score: Option<i32>,
    pub event: Option<u32>,
    pub team_a: Option<u32>,
    pub team_h: Option<u32>,
}

impl Fixture {
    // Whether the club plays this fixture at home
    pub fn is_home(&self, club_id: u32) -> bool {
        self.team_h == Some(club_id)
    }

    // The club's opponent in this fixture
    pub fn opponent(&self, club_id: u32) -> Option<u32> {
        if self.is_home(club_id) {
            self.team_a
        } else {
            self.team_h
        }
    }

    // One of the fixture's stats by name, such as "bps"
    pub fn stat(&self, name: &str) -> Option<&FixtureStats> {
        self.stats.iter().find(|stat| stat.s == name)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FixtureStats {
    pub s: String,           //type of stat (eg. red_cards, saves, bps, bonus)
    pub h: Vec<FixtureStat>, //home
    pub a: Vec<FixtureStat>, //away
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FixtureStat {
    pub element: u32,
    pub value: i32,
}
