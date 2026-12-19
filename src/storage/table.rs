use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Debug)]
pub struct LeagueTable {
    // An array of the entries of the draft league
    pub entries: Vec<TableEntry>,

    // The code of the draft league
    pub code: u32,

    // The name of the draft league
    pub name: String,

    // The scoring method for the leageu. Either CLASSIC or H2H
    pub scoring: Scoring,

    // Only present if league is H2H. A map between gameweek and a vector of unordered matches.
    pub matches: Option<HashMap<u32, Vec<TableH2HMatch>>>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TableEntry {
    // The code of the team
    pub team_code: u32,

    // The name of the draft league team
    pub team_name: String,

    // The total number of points of this team all season
    pub total_points: i32,

    // The total number of projected points of this team all season
    pub total_projected_points: i32,

    // The current number of total points of the team, as calculated by the official FPL site
    pub gw_points: i32,

    // The current number of points of the team, by calculating current metrics such as bps and
    // certain substitutions
    pub gw_projected_points: i32,

    // List of objects containing simple information about the projected points
    pub projected_points_explanation: Vec<ProjectedPointsExplanation>,

    // Name of the owner of the FPL team
    pub owner_name: String,

    // Array containing detailed information of each player
    pub players: Vec<TablePlayer>,

    // Struct containing H2H information
    pub h2h_info: Option<H2HInfo>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ProjectedPointsExplanation {
    // Name of player
    pub name: String,

    // Bonus points of the player if exists (diff in points and projected points)
    pub bonus_points: Option<i32>,

    // Points of the players if subbed on (not projected)
    pub subbed_points: Option<i32>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TablePlayer {
    // The ID of the player
    pub id: u32,

    // The full name of the player, concatenation of first name and second name
    pub full_name: String,

    // The display name used by FPL
    pub display_name: String,

    // The team the player plays for
    pub team: TableTeam,

    // The position the player has on FPL
    pub team_pos: Position,

    // The number of points of the player on FPL
    pub points: i32,

    // The number of points in the BPS (bonus point system)
    pub bps: i32,

    // The current projected number of points for the player considering information such as bps and
    // substitutions
    pub projected_points: i32,

    // An array containing the sources of the points of the player (not including projected points)
    pub point_sources: Vec<TablePointSource>,

    // The player's club's fixtures this gameweek, in kickoff order. Empty in a blank gameweek.
    pub fixtures: Vec<TableFixture>,

    // Whether or not the player is on the field either selected by the team owner or if
    // substituted in
    pub on_field: bool,

    // The pick number of the player on the FPL teams. Where 12-15 are the bench and the rest are
    // chosen by the team owner as playing
    pub pick_number: i32,

    // Whether or not this player has played any minutes this game week, therefore qualifying for
    // points
    pub has_played: bool,

    // Whether or not this player's fixtures are finished
    pub fixtures_finished: bool,

    // Whether or not the player has any fixtures this gameweek
    pub has_upcoming_fixtures: bool,

    // The type of injury status the player has as marked by the FPL Towers
    pub status: InjuryStatus,

    // The news for the player if there are any. This includes the injury message and when the player is expected to make a return.
    pub news: Option<String>,

    // Indicates whether or not the player is playing (or may play), benched (or may play)
    pub play_status: PlayStatus,
}

impl TablePlayer {
    pub fn selected_on_bench(&self) -> bool {
        self.pick_number >= 12
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TableTeam {
    // The team ID. Identifies the team in the FPL Json structures
    pub id: u32,

    // The name of the team
    pub name: String,

    // The short name of the team
    pub short_name: String,

    // The code of the team. Identifies the team in at least the icon URLs
    pub code: u32,

    // The URL pointing to a small image of this team's outfield shirt
    pub shirt_url: String,

    // The URL pointing to a small image of this team's goalkeeper shirt
    pub gk_shirt_url: String,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub enum Position {
    // The number of this position as used by FPL (1 GK, 2 DEF, 3 MID, 4 FWD)
    Gk = 1,
    Def = 2,
    Mid = 3,
    Fwd = 4,
}

impl Position {
    pub fn from_number(number: u32) -> Position {
        match number {
            1 => Self::Gk,
            2 => Self::Def,
            3 => Self::Mid,
            4 => Self::Fwd,
            _ => Self::Gk,
        }
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TableFixture {
    // The fixture ID, which the player's point sources refer to
    pub id: u32,

    // The short name of the opposing club (eg. ARS)
    pub opponent_short_name: String,

    // The full name of the opposing club
    pub opponent_name: String,

    // Whether the player's club plays at home
    pub is_home: bool,

    // The kickoff time in UTC (eg. 2026-10-31T15:00:00Z), if FPL has set it
    pub kickoff_time: Option<String>,

    // Whether the fixture has started
    pub started: bool,

    // Whether the fixture is over, as FPL's finished_provisional
    pub finished: bool,

    // The home and away clubs' goals, once the fixture has started
    pub home_score: Option<i32>,
    pub away_score: Option<i32>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TablePointSource {
    // The name of this point source (eg. Goals scored/Assists/Clean sheets)
    pub name: String,

    // The total number of points of this source as determined by FPL,
    // will vary by position and amount
    pub points_total: i32,

    // The amount of times this point source has happened
    pub amount: i32,

    // The fixture ID that this point comes from
    pub fixture: u32,

    // The identifying string for this point source type (used by FPL to calculate points)
    pub stat: String,
}

// Read from FPL's code ("h" or "c"), and sent to the frontend by name ("H2H" or "Classic").
// Any other code reads as Classic.
#[derive(Serialize, Deserialize, Debug, Clone, Copy)]
pub enum Scoring {
    #[serde(alias = "h")]
    H2H,
    #[serde(other)]
    Classic,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TableH2HMatch {
    pub gw: u32,
    pub league_entry_1: u32,
    pub league_entry_2: u32,
    pub started: bool,
    pub finished: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct H2HInfo {
    pub points: i32,
    pub matches_drawn: u32,
    pub matches_lost: u32,
    pub matches_played: u32,
    pub matches_won: u32,
    pub current_opponent: u32,
}

// Read from FPL's one-letter code, and sent to the frontend in lowercase ("available").
// Any other code reads as Available.
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum InjuryStatus {
    #[serde(alias = "d")]
    Doubt, // "d" Yellow marked
    #[serde(alias = "u", alias = "i", alias = "s", alias = "n")]
    Unavailable, // "u" Red marked (will not show up in list of players on FPL site)
    // I see no point currently to use these, but I will let them stay in case they mean something
    // and will refer their FPL status to Unavailable
    //Injured,        // "i" Red marked
    //Suspended,      // "s" Red marked
    //N,      // "n" Red marked (not available? what does n stand for?)
    // Last, because serde's fallback for unknown codes has to be the last variant
    #[serde(alias = "a", other)]
    Available, // "a" Green marked
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
#[serde(tag = "type")]
pub enum PlayStatus {
    // player is selected on the field and has either played or can't yet be benched.
    #[serde(rename = "playing")]
    Playing,

    // player is selected on the bench and is NOT guaranteed to be subbed in.
    #[serde(rename = "benched")]
    Benched,

    // player is selected on the bench and is guaranteed to be subbed in.
    #[serde(rename = "subbed_in")]
    SubbedIn { subbed_with: u32 },

    // player is selected on the fiedl and is guaranteed to be subbed off.
    #[serde(rename = "subbed_off")]
    SubbedOff { subbed_with: u32 },

    // not yet able to project what the status is for the player.
    #[serde(rename = "none")]
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoring_is_read_from_fpl_codes() {
        let h2h: Scoring = serde_json::from_str("\"h\"").unwrap();
        let classic: Scoring = serde_json::from_str("\"c\"").unwrap();
        let unknown: Scoring = serde_json::from_str("\"x\"").unwrap();

        assert!(matches!(h2h, Scoring::H2H));
        assert!(matches!(classic, Scoring::Classic));
        assert!(matches!(unknown, Scoring::Classic));
    }

    #[test]
    fn scoring_is_sent_to_the_frontend_by_name() {
        assert_eq!(serde_json::to_string(&Scoring::H2H).unwrap(), "\"H2H\"");
        assert_eq!(
            serde_json::to_string(&Scoring::Classic).unwrap(),
            "\"Classic\""
        );
    }

    #[test]
    fn injury_status_is_read_from_fpl_codes() {
        let read =
            |code: &str| -> InjuryStatus { serde_json::from_str(&format!("\"{code}\"")).unwrap() };

        assert_eq!(read("a"), InjuryStatus::Available);
        assert_eq!(read("d"), InjuryStatus::Doubt);
        assert_eq!(read("u"), InjuryStatus::Unavailable);
        assert_eq!(read("i"), InjuryStatus::Unavailable);
        assert_eq!(read("s"), InjuryStatus::Unavailable);
        assert_eq!(read("n"), InjuryStatus::Unavailable);
        assert_eq!(read("x"), InjuryStatus::Available);
    }

    #[test]
    fn injury_status_is_sent_to_the_frontend_in_lowercase() {
        assert_eq!(
            serde_json::to_string(&InjuryStatus::Doubt).unwrap(),
            "\"doubt\""
        );
    }
}
