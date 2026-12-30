// A complete season history: GW 1 to 8 finished, and GW 9 is the current gameweek before
// kickoff. Statistics count the finished gameweeks from the history and GW 9 from the live data.
//
// The values were counted by hand from the snapshot files: per gameweek, the starting XI with
// FPL's subs for everything but the points on the bench, which come from the other picked
// players.

use std::sync::LazyLock;

use serde_json::{json, Value};

use super::*;

// Built once by the first test that uses it, then shared by the others
static STATISTICS: LazyLock<Value> = LazyLock::new(|| {
    let (status, body) = get("complete-gw9-before-kickoff", "/statistics");
    assert_eq!(status, StatusCode::OK);
    serde_json::from_str(&body).unwrap()
});

#[track_caller]
fn statistic(id: &str) -> &'static Value {
    STATISTICS["statistics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|statistic| statistic["id"] == id)
        .unwrap_or_else(|| panic!("{id} is not in the statistics"))
}

#[track_caller]
fn expect_statistic(id: &str, team_name: &str, expected: impl Into<Value>) {
    let team = statistic(id)["teams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|team| team["team_name"] == team_name)
        .unwrap_or_else(|| panic!("{team_name} is not in {id}"));

    assert_eq!(team["value"], expected.into(), "{team_name}: {id}");
}

#[test]
fn finished_gameweeks_and_the_current_one_are_counted() {
    assert_eq!(STATISTICS["gameweeks"], json!([1, 2, 3, 4, 5, 6, 7, 8, 9]));
}

#[test]
fn yellow_cards_statistic_has_a_name_for_the_gui() {
    assert_eq!(statistic("yellow_cards")["name"], "Yellow");
}

#[test]
fn goals_per_team() {
    expect_statistic("goals_scored", TEAM_1, 11);
    expect_statistic("goals_scored", TEAM_2, 14);
    expect_statistic("goals_scored", TEAM_3, 17);
    expect_statistic("goals_scored", TEAM_4, 14);
    expect_statistic("goals_scored", TEAM_5, 16);
    expect_statistic("goals_scored", TEAM_6, 10);
}

#[test]
fn assists_per_team() {
    expect_statistic("assists", TEAM_1, 14);
    expect_statistic("assists", TEAM_2, 17);
    expect_statistic("assists", TEAM_3, 8);
    expect_statistic("assists", TEAM_4, 11);
    expect_statistic("assists", TEAM_5, 13);
    expect_statistic("assists", TEAM_6, 14);
}

#[test]
fn bonus_points_per_team() {
    expect_statistic("bonus", TEAM_1, 25);
    expect_statistic("bonus", TEAM_2, 35);
    expect_statistic("bonus", TEAM_3, 32);
    expect_statistic("bonus", TEAM_4, 34);
    expect_statistic("bonus", TEAM_5, 42);
    expect_statistic("bonus", TEAM_6, 39);
}

#[test]
fn one_pointers_per_team() {
    assert_eq!(statistic("one_pointers")["name"], "One Pointers");
    expect_statistic("one_pointers", TEAM_1, 16);
    expect_statistic("one_pointers", TEAM_2, 19);
    expect_statistic("one_pointers", TEAM_3, 24);
    expect_statistic("one_pointers", TEAM_4, 23);
    expect_statistic("one_pointers", TEAM_5, 19);
    expect_statistic("one_pointers", TEAM_6, 22);
}

#[test]
fn luck_per_team() {
    assert_eq!(statistic("luck")["name"], "Unluck");
    expect_statistic("luck", TEAM_1, -1.06);
    expect_statistic("luck", TEAM_2, -6.93);
    expect_statistic("luck", TEAM_3, -1.41);
    expect_statistic("luck", TEAM_4, -3.71);
    expect_statistic("luck", TEAM_5, -0.39);
    expect_statistic("luck", TEAM_6, -4.84);
}

#[test]
fn defensive_contribution_points_per_team() {
    expect_statistic("defensive_contribution", TEAM_1, 16);
    expect_statistic("defensive_contribution", TEAM_2, 14);
    expect_statistic("defensive_contribution", TEAM_3, 12);
    expect_statistic("defensive_contribution", TEAM_4, 20);
    expect_statistic("defensive_contribution", TEAM_5, 16);
    expect_statistic("defensive_contribution", TEAM_6, 18);
}

#[test]
fn clean_sheet_points_per_team() {
    expect_statistic("clean_sheets", TEAM_1, 64);
    expect_statistic("clean_sheets", TEAM_2, 71);
    expect_statistic("clean_sheets", TEAM_3, 53);
    expect_statistic("clean_sheets", TEAM_4, 37);
    expect_statistic("clean_sheets", TEAM_5, 48);
    expect_statistic("clean_sheets", TEAM_6, 67);
}

#[test]
fn yellow_cards_per_team() {
    expect_statistic("yellow_cards", TEAM_1, 14);
    expect_statistic("yellow_cards", TEAM_2, 16);
    expect_statistic("yellow_cards", TEAM_3, 14);
    expect_statistic("yellow_cards", TEAM_4, 15);
    expect_statistic("yellow_cards", TEAM_5, 3);
    expect_statistic("yellow_cards", TEAM_6, 9);
}

#[test]
fn red_cards_per_team() {
    expect_statistic("red_cards", TEAM_1, 0);
    expect_statistic("red_cards", TEAM_2, 0);
    expect_statistic("red_cards", TEAM_3, 1);
    expect_statistic("red_cards", TEAM_4, 0);
    expect_statistic("red_cards", TEAM_5, 1);
    expect_statistic("red_cards", TEAM_6, 0);
}

#[test]
fn yellow_and_red_cards_per_team() {
    expect_statistic("cards", TEAM_1, 14);
    expect_statistic("cards", TEAM_2, 16);
    expect_statistic("cards", TEAM_3, 15);
    expect_statistic("cards", TEAM_4, 15);
    expect_statistic("cards", TEAM_5, 4);
    expect_statistic("cards", TEAM_6, 9);
}

#[test]
fn penalties_missed_per_team() {
    expect_statistic("penalties_missed", TEAM_1, 2);
    expect_statistic("penalties_missed", TEAM_2, 0);
    expect_statistic("penalties_missed", TEAM_3, 0);
    expect_statistic("penalties_missed", TEAM_4, 0);
    expect_statistic("penalties_missed", TEAM_5, 0);
    expect_statistic("penalties_missed", TEAM_6, 0);
}

// GW 9 has not kicked off, so only GW 1 to 8 give points
#[test]
fn points_on_the_bench_per_team() {
    expect_statistic("bench_points", TEAM_1, 107);
    expect_statistic("bench_points", TEAM_2, 45);
    expect_statistic("bench_points", TEAM_3, 89);
    expect_statistic("bench_points", TEAM_4, 89);
    expect_statistic("bench_points", TEAM_5, 20);
    expect_statistic("bench_points", TEAM_6, 42);
}

// Team 01 and Team 03 both have 14, so they are ordered by name
#[test]
fn teams_are_ordered_by_yellow_cards() {
    let teams = &statistic("yellow_cards")["teams"];

    assert_eq!(teams[0]["team_name"], TEAM_2);
    assert_eq!(teams[1]["team_name"], TEAM_4);
    assert_eq!(teams[2]["team_name"], TEAM_1);
    assert_eq!(teams[3]["team_name"], TEAM_3);
    assert_eq!(teams[4]["team_name"], TEAM_6);
    assert_eq!(teams[5]["team_name"], TEAM_5);
}

#[test]
fn teams_in_statistics_have_the_same_team_code_as_in_the_table() {
    assert_eq!(statistic("yellow_cards")["teams"][0]["team_code"], 138590);
}
