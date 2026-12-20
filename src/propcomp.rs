// Computes the basic properties from endpoint objects
// Some functions expect the callers to ensure the input is valid.
//
// Sometimes team_id and entry_id are used as an ID for a FPL league team.
// There are two different IDs for each league team and it is not exactly
// understood what the difference is, but they both are used for different
// parts of the FPL api.
use crate::storage::{
    table::{Scoring, TableFixture, TablePointSource, TableTeam},
    FplEndpoints,
};
use crate::structs::{
    live::{Element as LiveElement, Fixture as LiveFixture, FixtureStat},
    staticinfo::Element as StaticElement,
    teamgw::{Pick as TeamGwPick, TeamGw},
    teaminfo::Entry as TeamInfoEntry,
};

// The player's news, or None if FPL sends none or an empty string
pub fn get_player_news(player: &StaticElement) -> Option<String> {
    player.news.clone().filter(|news| !news.is_empty())
}

// "is on field" happens if the player was selected to play on field or is a part of the substitutes
pub fn compute_player_is_on_field(pick: &TeamGwPick, team_gw: &TeamGw) -> bool {
    let selected_on_field = pick.position <= 11;
    let substituted_in = team_gw.subbed_in(pick.element);
    let substituted_out = team_gw.subbed_out(pick.element);

    (selected_on_field && !substituted_out) || substituted_in
}

pub fn compute_player_fixtures_has_finished(
    endpoints: &FplEndpoints,
    player: &LiveElement,
) -> bool {
    let fixtures = get_player_current_fixtures(endpoints, player);
    fixtures.iter().all(|fixture| fixture.finished_provisional)
}

pub fn compute_player_has_upcoming_fixtures(
    endpoints: &FplEndpoints,
    player: &LiveElement,
) -> bool {
    let fixtures = get_player_current_fixtures(endpoints, player);
    fixtures.iter().any(|f| !f.started)
}

// None if the player's club is missing from bootstrap-static
pub fn build_player_team(endpoints: &FplEndpoints, player: &StaticElement) -> Option<TableTeam> {
    let club = endpoints.club(player.team)?;
    Some(TableTeam {
        id: club.id,
        name: String::from(&club.name),
        short_name: String::from(&club.short_name),
        code: club.code,
        shirt_url: format!(
            "https://draft.premierleague.com/dist/img/shirts/standard/shirt_{}-36.png",
            club.code
        ),
        gk_shirt_url: format!(
            "https://draft.premierleague.com/dist/img/shirts/standard/shirt_{}_1-36.png",
            club.code
        ),
    })
}

// Projected points calculates the sum of the points from all point sources and if calculates how
// many bonus points the BPS would give the player. Does not calculate bonus points if bonus has
// already been applied to the player.
// Returns 0 if there are no fixtures for the player
pub fn compute_player_projected_points(
    endpoints: &FplEndpoints,
    player: &LiveElement,
    player_id: u32,
) -> i32 {
    let fixture_ids = get_player_current_fixtures(endpoints, player);

    let mut points = 0;
    for fixture in fixture_ids {
        let point_sources = player.points_in(fixture.id);
        let mut bonus_accounted_for = false;
        for p in point_sources {
            points += p.points;
            if p.stat.eq("bonus") {
                bonus_accounted_for = true;
            }
        }
        if !bonus_accounted_for {
            points += compute_bonus_points(fixture, player_id);
        }
    }

    points
}

// The fixtures of the player's club this gameweek, with the opponent seen from the player's side
pub fn build_player_fixtures(
    endpoints: &FplEndpoints,
    static_player: &StaticElement,
    live_player: &LiveElement,
) -> Vec<TableFixture> {
    let mut fixtures: Vec<TableFixture> = get_player_current_fixtures(endpoints, live_player)
        .into_iter()
        .filter_map(|fixture| {
            let is_home = fixture.is_home(static_player.team);
            let opponent_id = fixture.opponent(static_player.team)?;
            let opponent = endpoints.club(opponent_id)?;
            Some(TableFixture {
                id: fixture.id,
                opponent_short_name: String::from(&opponent.short_name),
                opponent_name: String::from(&opponent.name),
                is_home,
                kickoff_time: fixture.kickoff_time.clone(),
                started: fixture.started,
                finished: fixture.finished_provisional,
                home_score: fixture.team_h_score,
                away_score: fixture.team_a_score,
            })
        })
        .collect();
    fixtures.sort_by(|a, b| a.kickoff_time.cmp(&b.kickoff_time));
    fixtures
}

pub fn build_player_point_sources(
    endpoints: &FplEndpoints,
    player: &LiveElement,
) -> Vec<TablePointSource> {
    let mut point_sources = Vec::new();
    let fixture_ids = get_player_current_fixtures(endpoints, player);

    for fixture in fixture_ids {
        let live_points = player.points_in(fixture.id);
        for live_point in live_points {
            let src = TablePointSource {
                name: live_point.name.clone(),
                amount: live_point.value,
                points_total: live_point.points,
                stat: live_point.stat.clone(),
                fixture: fixture.id,
            };
            point_sources.push(src);
        }
    }

    point_sources
}

// Projects bonus points from BPS. FPL now sends bonus in its live data during matches, so
// this rarely changes a result, but it is kept on purpose as a fallback in case FPL stops.
fn compute_bonus_points(fixture: &LiveFixture, player_id: u32) -> i32 {
    let fixture_minutes = fixture.minutes;
    let Some(stat) = fixture.stat("bps") else {
        return 0;
    };

    let mut bps: Vec<FixtureStat> = Vec::new();
    bps.extend(stat.a.to_vec());
    bps.extend(stat.h.to_vec());

    if bps.len() < 3 {
        return 0;
    }

    bps.sort_by_key(|x| std::cmp::Reverse(x.value));

    let player_bps = match bps.iter().find(|x| x.element == player_id) {
        Some(stat) => stat.value,
        None => 0,
    };

    if player_bps < 10 && fixture_minutes < 15 {
        return 0;
    }

    match player_bps {
        0 => 0,
        x if x == bps[0].value => 3,
        x if x == bps[1].value => 2,
        x if x == bps[2].value => 1,
        _ => 0,
    }
}

pub fn get_player_current_fixtures<'a>(
    endpoints: &'a FplEndpoints,
    player: &LiveElement,
) -> Vec<&'a LiveFixture> {
    player
        .fixture_ids()
        .into_iter()
        .filter_map(|fixture_id| endpoints.live_fixture(fixture_id))
        .collect()
}

pub fn get_league_name(endpoints: &FplEndpoints) -> String {
    String::from(&endpoints.details.league.name)
}

pub fn get_league_id(endpoints: &FplEndpoints) -> u32 {
    endpoints.details.league.id
}

pub fn get_league_scoring(endpoints: &FplEndpoints) -> Scoring {
    endpoints.details.league.scoring
}

pub fn get_team_name(endpoints: &FplEndpoints, entry_id: u32) -> String {
    read_team_info(endpoints, entry_id, "<Team Name Unknown>", |entry| {
        entry.name.clone()
    })
}

pub fn get_team_owner_name(endpoints: &FplEndpoints, entry_id: u32) -> String {
    read_team_info(endpoints, entry_id, "<Team Owner Unknown>", |entry| {
        format!("{} {}", entry.player_first_name, entry.player_last_name)
    })
}

// A value read from a team's info, or the placeholder if the team's info is missing
fn read_team_info(
    endpoints: &FplEndpoints,
    entry_id: u32,
    placeholder: &str,
    read: impl Fn(&TeamInfoEntry) -> String,
) -> String {
    match endpoints.team_info(entry_id) {
        Some(entry) => read(entry),
        None => {
            tracing::warn!("Did not find team with id {} in endpoints", entry_id);
            String::from(placeholder)
        }
    }
}

// None if the team has no H2H match this gameweek, for example in a classic league
pub fn get_current_h2h_opponent(endpoints: &FplEndpoints, entry_id: u32) -> Option<u32> {
    let current_gw = endpoints
        .current_gw()
        .expect("Current event (gw) not present in endpoints when computing properties");

    // H2H matches identify teams by league entry id
    let league_entry_id = get_league_entry_id(endpoints, entry_id)?;
    let opponent = endpoints
        .details
        .matches
        .as_ref()?
        .iter()
        .filter(|league_match| league_match.event == current_gw)
        .find_map(|league_match| league_match.opponent(league_entry_id))?;
    get_entry_id(endpoints, opponent)
}

// None if the entry id is not in the league
pub fn get_league_entry_id(endpoints: &FplEndpoints, entry_id: u32) -> Option<u32> {
    endpoints.league_entry(entry_id).map(|entry| entry.id)
}

// None if the league entry id is not in the league
pub fn get_entry_id(endpoints: &FplEndpoints, league_entry_id: u32) -> Option<u32> {
    endpoints
        .league_entry_by_id(league_entry_id)
        .map(|entry| entry.entry_id)
}

#[cfg(test)]
mod tests {
    use crate::client::Client;
    use crate::{fetcher, initializer};

    #[tokio::test]
    async fn player_is_found_by_id_when_ids_have_gaps() {
        let root = env!("CARGO_MANIFEST_DIR");
        let api = format!("{root}/tests/snapshots/2026-10-31-gw8-finished-gw/api");
        let client = Client::new_local(Some(api)).unwrap();
        let context = initializer::initialize_app_context(&client, 26952)
            .await
            .unwrap();
        let mut endpoints = fetcher::fetch_and_initialize_endpoints(&client, context, &mut None)
            .await
            .unwrap();

        // Removing the first player leaves a gap, as if FPL had removed a player
        endpoints.static_info.elements.remove(0);

        let player = endpoints.static_player(350).unwrap();
        assert_eq!(player.full_name(), "Alisson Becker");
    }
}

// Hand-written tests of the bonus projection. No snapshot exercises it, because FPL
// already sends bonus in its live data during matches.
#[cfg(test)]
mod bonus_tests {
    use super::*;
    use serde_json::json;

    // A fixture at the given minute, with BPS as (player id, bps) for the home side
    fn fixture(minutes: i32, bps: &[(u32, i32)]) -> LiveFixture {
        let bps: Vec<_> = bps
            .iter()
            .map(|(element, value)| json!({ "element": element, "value": value }))
            .collect();
        serde_json::from_value(json!({
            "id": 1,
            "started": true,
            "stats": [{ "s": "bps", "h": bps, "a": [] }],
            "finished": false,
            "finished_provisional": false,
            "minutes": minutes,
        }))
        .unwrap()
    }

    #[test]
    fn top_three_get_three_two_and_one() {
        let fixture = fixture(90, &[(1, 40), (2, 30), (3, 20), (4, 10)]);

        assert_eq!(compute_bonus_points(&fixture, 1), 3);
        assert_eq!(compute_bonus_points(&fixture, 2), 2);
        assert_eq!(compute_bonus_points(&fixture, 3), 1);
        assert_eq!(compute_bonus_points(&fixture, 4), 0);
    }

    // As in FPL, both get 3 and the next gets 1
    #[test]
    fn tie_for_first_place() {
        let fixture = fixture(90, &[(1, 40), (2, 40), (3, 30), (4, 20)]);

        assert_eq!(compute_bonus_points(&fixture, 1), 3);
        assert_eq!(compute_bonus_points(&fixture, 2), 3);
        assert_eq!(compute_bonus_points(&fixture, 3), 1);
        assert_eq!(compute_bonus_points(&fixture, 4), 0);
    }

    // As in FPL, both get 2 and nobody gets 1
    #[test]
    fn tie_for_second_place() {
        let fixture = fixture(90, &[(1, 40), (2, 30), (3, 30), (4, 20)]);

        assert_eq!(compute_bonus_points(&fixture, 1), 3);
        assert_eq!(compute_bonus_points(&fixture, 2), 2);
        assert_eq!(compute_bonus_points(&fixture, 3), 2);
        assert_eq!(compute_bonus_points(&fixture, 4), 0);
    }

    // As in FPL, both get 1
    #[test]
    fn tie_for_third_place() {
        let fixture = fixture(90, &[(1, 40), (2, 30), (3, 20), (4, 20), (5, 10)]);

        assert_eq!(compute_bonus_points(&fixture, 3), 1);
        assert_eq!(compute_bonus_points(&fixture, 4), 1);
        assert_eq!(compute_bonus_points(&fixture, 5), 0);
    }

    #[test]
    fn no_bonus_with_fewer_than_three_players_in_the_bps_list() {
        let fixture = fixture(90, &[(1, 40), (2, 30)]);

        assert_eq!(compute_bonus_points(&fixture, 1), 0);
        assert_eq!(compute_bonus_points(&fixture, 2), 0);
    }

    // Before the 15th minute, a player needs at least 10 BPS to be projected any bonus
    #[test]
    fn early_in_a_match_low_bps_gives_no_bonus() {
        let fixture = fixture(10, &[(1, 12), (2, 8), (3, 7)]);

        assert_eq!(compute_bonus_points(&fixture, 1), 3);
        assert_eq!(compute_bonus_points(&fixture, 2), 0);
        assert_eq!(compute_bonus_points(&fixture, 3), 0);
    }

    #[test]
    fn player_missing_from_the_bps_list_gets_no_bonus() {
        let fixture = fixture(90, &[(1, 40), (2, 30), (3, 20)]);

        assert_eq!(compute_bonus_points(&fixture, 99), 0);
    }
}
