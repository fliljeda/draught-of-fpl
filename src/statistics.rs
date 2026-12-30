// Builds the statistics sent to the frontend, over the finished gameweeks in the history and
// the current gameweek. A statistic that adds something up for the players whose points counted,
// or for those whose points didn't, is one more entry in PLAYER_STATISTICS. A statistic of another kind gets its own build_
// function, added to the list in build_statistics.

use crate::propcomp;
use crate::storage::history::{Gameweek, History};
use crate::storage::statistics::{Statistic, StatisticTeam, Statistics};
use crate::storage::FplEndpoints;
use crate::structs::live::Element as LiveElement;

// A statistic that adds up a value of each of a team's players in players
struct PlayerStatistic {
    id: &'static str,
    name: &'static str,
    players: Players,
    value: fn(&LiveElement) -> f64,
}

// Which of a team's picked players a statistic adds up
enum Players {
    // The players whose points counted: the starting XI with the subs FPL has made so far.
    // Our projected subs are not used.
    Counted,
    // The other picked players: the bench, and starters FPL subbed off
    Benched,
}

const PLAYER_STATISTICS: [PlayerStatistic; 12] = [
    PlayerStatistic {
        id: "goals_scored",
        name: "Goals",
        players: Players::Counted,
        value: |player| player.stats.goals_scored.unwrap_or(0) as f64,
    },
    PlayerStatistic {
        id: "assists",
        name: "Assists",
        players: Players::Counted,
        value: |player| player.stats.assists.unwrap_or(0) as f64,
    },
    PlayerStatistic {
        id: "bonus",
        name: "Bonus points",
        players: Players::Counted,
        value: |player| player.stats.bonus.unwrap_or(0) as f64,
    },
    PlayerStatistic {
        id: "one_pointers",
        name: "One Pointers",
        players: Players::Counted,
        value: |player| compute_one_pointer(player) as f64,
    },
    PlayerStatistic {
        id: "luck",
        name: "Unluck (xG/xA diff)",
        players: Players::Counted,
        value: compute_luck,
    },
    PlayerStatistic {
        id: "defensive_contribution",
        name: "Def. contribution",
        players: Players::Counted,
        value: |player| get_points_from(player, "defensive_contribution") as f64,
    },
    // Points rather than clean sheets, since a clean sheet is worth more to a defender
    PlayerStatistic {
        id: "clean_sheets",
        name: "Clean sheet points",
        players: Players::Counted,
        value: |player| get_points_from(player, "clean_sheets") as f64,
    },
    PlayerStatistic {
        id: "yellow_cards",
        name: "Yellow",
        players: Players::Counted,
        value: |player| player.stats.yellow_cards.unwrap_or(0) as f64,
    },
    PlayerStatistic {
        id: "red_cards",
        name: "Red",
        players: Players::Counted,
        value: |player| player.stats.red_cards.unwrap_or(0) as f64,
    },
    // A second yellow in a match gives a yellow and a red, so it counts as two cards
    PlayerStatistic {
        id: "cards",
        name: "Yellow + red",
        players: Players::Counted,
        value: |player| {
            (player.stats.yellow_cards.unwrap_or(0) + player.stats.red_cards.unwrap_or(0)) as f64
        },
    },
    PlayerStatistic {
        id: "penalties_missed",
        name: "Penalties missed",
        players: Players::Counted,
        value: |player| player.stats.penalties_missed.unwrap_or(0) as f64,
    },
    PlayerStatistic {
        id: "bench_points",
        name: "Bench points",
        players: Players::Benched,
        value: |player| player.stats.total_points as f64,
    },
];

// The points a player got from one kind of point source, such as "clean_sheets", in all their
// fixtures of the gameweek
fn get_points_from(player: &LiveElement, stat: &str) -> i32 {
    player
        .explain
        .iter()
        .flat_map(|fixture| &fixture.0)
        .filter(|point| point.stat == stat)
        .map(|point| point.points)
        .sum()
}

// One point, or no points with a yellow card, counts as one "One Pointer"
fn compute_one_pointer(player: &LiveElement) -> i32 {
    let points = player.stats.total_points;
    if points == 1 || (points == 0 && player.stats.yellow_cards.unwrap_or(0) > 0) {
        1
    } else {
        0
    }
}

// Expected minus actual goals and assists, added together
fn compute_luck(player: &LiveElement) -> f64 {
    let stats = &player.stats;
    (stats.expected_goals.unwrap_or(0.0) - stats.goals_scored.unwrap_or(0) as f64)
        + (stats.expected_assists.unwrap_or(0.0) - stats.assists.unwrap_or(0) as f64)
}

pub fn build_statistics(endpoints: &FplEndpoints, history: &History) -> Statistics {
    let current = get_current_gameweek(endpoints, history);
    let mut gameweeks: Vec<(u32, &Gameweek)> = history
        .gameweeks
        .iter()
        .map(|(gw, gameweek)| (*gw, gameweek))
        .collect();
    if let Some((gw, gameweek)) = &current {
        gameweeks.push((*gw, gameweek));
    }

    let statistics = PLAYER_STATISTICS
        .iter()
        .map(|statistic| build_player_statistic(endpoints, &gameweeks, statistic))
        .collect();

    Statistics {
        gameweeks: gameweeks.iter().map(|(gw, _)| *gw).collect(),
        statistics,
    }
}

// The current gameweek from the data fetched every minute, or None if it is already in the
// history or the season has not started
fn get_current_gameweek(endpoints: &FplEndpoints, history: &History) -> Option<(u32, Gameweek)> {
    let gw = endpoints.current_gw()?;
    if history.gameweeks.contains_key(&gw) {
        return None;
    }
    let gameweek = Gameweek {
        live: endpoints.live.clone(),
        teams_gws: endpoints.teams_gws.clone(),
    };
    Some((gw, gameweek))
}

fn build_player_statistic(
    endpoints: &FplEndpoints,
    gameweeks: &[(u32, &Gameweek)],
    statistic: &PlayerStatistic,
) -> Statistic {
    let mut teams: Vec<StatisticTeam> = endpoints
        .details
        .league_entries
        .iter()
        .map(|entry| {
            let value = gameweeks
                .iter()
                .map(|(_, gameweek)| compute_team_value(gameweek, entry.entry_id, statistic))
                .sum::<f64>();
            // Expected goals and assists have two decimals; round away floating-point noise.
            let value = (value * 100.0).round() / 100.0;
            StatisticTeam {
                team_code: entry.entry_id,
                team_name: propcomp::get_team_name(endpoints, entry.entry_id),
                value: value.into(),
            }
        })
        .collect();
    // Highest first. Teams with the same value are ordered by name, so the order never jumps.
    teams.sort_by(|a, b| {
        b.value
            .as_f64()
            .total_cmp(&a.value.as_f64())
            .then(a.team_name.cmp(&b.team_name))
    });

    Statistic {
        id: String::from(statistic.id),
        name: String::from(statistic.name),
        teams,
    }
}

// Adds up the statistic's value over the team's players in the gameweek
fn compute_team_value(gameweek: &Gameweek, entry_id: u32, statistic: &PlayerStatistic) -> f64 {
    let Some(team_gw) = gameweek.teams_gws.get(&entry_id) else {
        return 0.0;
    };
    team_gw
        .picks
        .iter()
        .filter(|pick| {
            let counted = propcomp::compute_player_is_on_field(pick, team_gw);
            match statistic.players {
                Players::Counted => counted,
                Players::Benched => !counted,
            }
        })
        .filter_map(|pick| gameweek.live.elements.get(&pick.element))
        .map(statistic.value)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TEAM: u32 = 1;

    // A gameweek where the team picked players 1 to 15 in that order, FPL subbed player 12 in
    // for player 1, and players 1, 2, 12 and 13 got a yellow card
    fn gameweek_with_yellows() -> Gameweek {
        let picks: Vec<_> = (1..=15)
            .map(|id| json!({ "element": id, "position": id }))
            .collect();
        let team_gw = json!({
            "picks": picks,
            "subs": [{ "element_in": 12, "element_out": 1, "event": 1 }],
        });
        let player = |yellow_cards: i32| {
            json!({
                "explain": [],
                "stats": { "minutes": 90, "bps": 0, "total_points": 0, "yellow_cards": yellow_cards },
            })
        };
        let live = json!({
            "elements": { "1": player(1), "2": player(1), "3": player(0), "12": player(1), "13": player(1) },
            "fixtures": [],
        });
        Gameweek {
            live: serde_json::from_value(live).unwrap(),
            teams_gws: [(TEAM, serde_json::from_value(team_gw).unwrap())].into(),
        }
    }

    const YELLOW_CARDS: PlayerStatistic = PlayerStatistic {
        id: "yellow_cards",
        name: "Yellow cards",
        players: Players::Counted,
        value: |player| player.stats.yellow_cards.unwrap_or(0) as f64,
    };

    const BENCHED_YELLOW_CARDS: PlayerStatistic = PlayerStatistic {
        id: "benched_yellow_cards",
        name: "Benched yellow cards",
        players: Players::Benched,
        value: |player| player.stats.yellow_cards.unwrap_or(0) as f64,
    };

    fn player_with_points(total_points: i32, yellow_cards: i32) -> LiveElement {
        serde_json::from_value(json!({
            "explain": [],
            "stats": {
                "minutes": 90,
                "bps": 0,
                "total_points": total_points,
                "yellow_cards": yellow_cards,
            }
        }))
        .unwrap()
    }

    // Player 2 started, and player 12 came in for player 1. Player 1 was subbed off and player
    // 13 stayed on the bench, so their cards don't count.
    #[test]
    fn only_players_whose_points_counted_are_added_up() {
        let gameweek = gameweek_with_yellows();

        assert_eq!(compute_team_value(&gameweek, TEAM, &YELLOW_CARDS), 2.0);
    }

    // Player 1 was subbed off and player 13 stayed on the bench
    #[test]
    fn benched_players_are_the_ones_whose_points_did_not_count() {
        let gameweek = gameweek_with_yellows();

        assert_eq!(
            compute_team_value(&gameweek, TEAM, &BENCHED_YELLOW_CARDS),
            2.0
        );
    }

    #[test]
    fn one_pointers_include_one_point_players_and_zero_point_bookings() {
        assert_eq!(compute_one_pointer(&player_with_points(1, 0)), 1);
        assert_eq!(compute_one_pointer(&player_with_points(0, 1)), 1);
        assert_eq!(compute_one_pointer(&player_with_points(0, 0)), 0);
        assert_eq!(compute_one_pointer(&player_with_points(2, 1)), 0);
    }

    #[test]
    fn luck_combines_expected_and_actual_goals_and_assists() {
        let player: LiveElement = serde_json::from_value(json!({
            "explain": [],
            "stats": {
                "minutes": 90,
                "bps": 0,
                "total_points": 0,
                "expected_goals": 1.25,
                "expected_assists": 0.5,
                "goals_scored": 1,
                "assists": 1,
            }
        }))
        .unwrap();

        assert_eq!(compute_luck(&player), -0.25);
    }

    // A double gameweek with a clean sheet in both fixtures, and a goal that is not added
    #[test]
    fn points_from_one_kind_of_point_source_are_added_up_over_all_fixtures() {
        let player = json!({
            "explain": [
                [[{ "name": "Clean sheets", "points": 4, "value": 1, "stat": "clean_sheets" },
                  { "name": "Goals scored", "points": 6, "value": 1, "stat": "goals_scored" }], 10],
                [[{ "name": "Clean sheets", "points": 4, "value": 1, "stat": "clean_sheets" }], 11],
            ],
            "stats": { "minutes": 180, "bps": 0, "total_points": 14 },
        });
        let player: LiveElement = serde_json::from_value(player).unwrap();

        assert_eq!(get_points_from(&player, "clean_sheets"), 8);
    }

    #[test]
    fn team_without_picks_in_a_gameweek_counts_zero() {
        let gameweek = gameweek_with_yellows();

        assert_eq!(compute_team_value(&gameweek, 99, &YELLOW_CARDS), 0.0);
    }
}
