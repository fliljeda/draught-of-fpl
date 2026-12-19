// Computes the basic properties from endpoint objects
// Some functions expect the callers to ensure the input is valid.
//
// Sometimes team_id and entry_id are used as an ID for a FPL league team.
// There are two different IDs for each league team and it is not exactly
// understood what the difference is, but they both are used for different
// parts of the FPL api.
use crate::storage::{
    table::{InjuryStatus, Scoring, TableFixture, TablePointSource, TableTeam},
    FplEndpoints,
};
use crate::structs::{
    live::{
        Element as LiveElement, Explain, Fixture as LiveFixture, FixtureStat, Point as LivePoint,
    },
    staticinfo::Element as StaticElement,
    teamgw::{Pick as TeamGwPick, TeamGw},
    teaminfo::Entry as TeamInfoEntry,
};

// Gets the display name for a FPL player
pub fn get_player_display_name(player: &StaticElement) -> String {
    String::from(&player.web_name)
}

pub fn get_player_full_name(player: &StaticElement) -> String {
    format!("{} {}", player.first_name, player.second_name)
}

pub fn get_player_position(player: &StaticElement) -> u32 {
    player.element_type
}

pub fn get_player_points(player: &LiveElement) -> i32 {
    player.stats.total_points
}

pub fn get_player_bps(player: &LiveElement) -> i32 {
    player.stats.bps
}

pub fn get_player_injury_status(player: &StaticElement) -> InjuryStatus {
    InjuryStatus::from_fpl_str(&player.status)
}

pub fn get_player_news(player: &StaticElement) -> Option<String> {
    match &player.news {
        None => None,
        Some(x) if x.is_empty() => None,
        Some(x) => Some(x.clone()),
    }
}

// "is on field" happens if the player was selected to play on field or is a part of the substitutes
pub fn compute_player_is_on_field(pick: &TeamGwPick, team_gw: &TeamGw) -> bool {
    let selected_on_field = pick.position <= 11;
    let substituted_in = team_gw
        .subs
        .iter()
        .find(|x| x.element_in == pick.element)
        .is_some();
    let substituted_out = team_gw
        .subs
        .iter()
        .find(|x| x.element_out == pick.element)
        .is_some();

    (selected_on_field && !substituted_out) || substituted_in
}

pub fn compute_player_has_played(player: &LiveElement) -> bool {
    player.stats.minutes > 0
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
pub fn compute_player_team(endpoints: &FplEndpoints, player: &StaticElement) -> Option<TableTeam> {
    let team = endpoints
        .static_info
        .teams
        .iter()
        .find(|team| player.team == team.id)?;
    Some(TableTeam {
        id: team.id,
        name: String::from(&team.name),
        short_name: String::from(&team.short_name),
        code: team.code,
        shirt_url: format!(
            "https://draft.premierleague.com/dist/img/shirts/standard/shirt_{}-36.png",
            team.code
        ),
        gk_shirt_url: format!(
            "https://draft.premierleague.com/dist/img/shirts/standard/shirt_{}_1-36.png",
            team.code
        ),
    })
}

// Projected points calculates the sum of the points from all point sources and if calculates how
// many bonus points the BPS would give the player. Does not calculate bonus points if bonus has
// already been applied to the player.
// Returns 0 if there are no fixtures for the player
pub fn get_player_projected_points(
    endpoints: &FplEndpoints,
    player: &LiveElement,
    player_id: u32,
) -> i32 {
    let fixture_ids = get_player_current_fixtures(endpoints, player);

    let mut points = 0;
    for fixture in fixture_ids {
        let point_sources = calculate_point_sources(&player.explain, fixture.id);
        let mut bonus_accounted_for = false;
        for p in point_sources {
            points += p.points;
            if p.stat.eq("bonus") {
                bonus_accounted_for = true;
            }
        }
        if !bonus_accounted_for {
            points += calculate_bonus_points(fixture, player_id);
        }
    }

    points
}

// The fixtures of the player's club this gameweek, with the opponent seen from the player's side
pub fn get_player_fixtures(
    endpoints: &FplEndpoints,
    static_player: &StaticElement,
    live_player: &LiveElement,
) -> Vec<TableFixture> {
    let mut fixtures: Vec<TableFixture> = get_player_current_fixtures(endpoints, live_player)
        .into_iter()
        .filter_map(|fixture| {
            let is_home = fixture.team_h == Some(static_player.team);
            let opponent_id = if is_home {
                fixture.team_a?
            } else {
                fixture.team_h?
            };
            let opponent = endpoints
                .static_info
                .teams
                .iter()
                .find(|team| team.id == opponent_id)?;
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

pub fn get_player_point_sources(
    endpoints: &FplEndpoints,
    player: &LiveElement,
) -> Vec<TablePointSource> {
    let mut point_sources = Vec::new();
    let fixture_ids = get_player_current_fixtures(endpoints, player);

    for fixture in fixture_ids {
        let live_points = calculate_point_sources(&player.explain, fixture.id);
        for live_point in live_points {
            let src = TablePointSource {
                name: live_point.name,
                amount: live_point.value,
                points_total: live_point.points,
                stat: live_point.stat,
                fixture: fixture.id,
            };
            point_sources.push(src);
        }
    }

    point_sources
}

// The player's point sources in one fixture. The fixture ids come from the same explain list,
// so a fixture without point sources does not happen in practice.
fn calculate_point_sources(explain: &[Explain], fixture_id: u32) -> Vec<LivePoint> {
    explain
        .iter()
        .find(|fixture| fixture.1 == fixture_id)
        .map(|fixture| fixture.0.clone())
        .unwrap_or_default()
}

// Projects bonus points from BPS. FPL now sends bonus in its live data during matches, so
// this rarely changes a result, but it is kept on purpose as a fallback in case FPL stops.
fn calculate_bonus_points(fixture: &LiveFixture, player_id: u32) -> i32 {
    let fixture_minutes = fixture.minutes;
    for stat in fixture.stats.iter() {
        if stat.s.eq("bps") {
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

            let bonus = match player_bps {
                0 => 0,
                x if x == bps[0].value => 3,
                x if x == bps[1].value => 2,
                x if x == bps[2].value => 1,
                _ => 0,
            };

            return bonus;
        }
    }
    0
}

pub fn get_player_current_fixtures<'a>(
    endpoints: &'a FplEndpoints,
    player: &LiveElement,
) -> Vec<&'a LiveFixture> {
    let ids = get_player_current_fixture_ids(player);
    let mut fixtures = Vec::new();
    let live_fixtures = &endpoints.live.fixtures;
    for fixture in live_fixtures.iter() {
        for id in ids.iter() {
            if *id == fixture.id {
                fixtures.push(fixture);
            }
        }
    }
    fixtures
}

pub fn get_player_current_fixture_ids(player: &LiveElement) -> Vec<u32> {
    player.explain.iter().map(|fixture| fixture.1).collect()
}

pub fn get_league_name(endpoints: &FplEndpoints) -> String {
    String::from(&endpoints.details.league.name)
}

pub fn get_league_id(endpoints: &FplEndpoints) -> u32 {
    endpoints.details.league.id
}

pub fn get_league_scoring(endpoints: &FplEndpoints) -> Scoring {
    Scoring::from_fpl_str(&endpoints.details.league.scoring)
}

pub fn get_team_name(endpoints: &FplEndpoints, team_id: u32) -> String {
    let placeholder = String::from("<Team Name Unknown>");
    match get_team_info_entry(endpoints, team_id) {
        None => {
            tracing::warn!(
                "Calculating team name: Did not find team with id {} in endpoints",
                team_id
            );
            placeholder
        }
        Some(entry) => String::from(&entry.name),
    }
}

pub fn get_team_owner_name(endpoints: &FplEndpoints, team_id: u32) -> String {
    let placeholder = String::from("<Team Owner Unknown>");
    match get_team_info_entry(endpoints, team_id) {
        None => {
            tracing::warn!(
                "Calculating team owner name: Did not find team with id {} in endpoints",
                team_id
            );
            placeholder
        }
        Some(entry) => {
            format!("{} {}", entry.player_first_name, entry.player_last_name)
        }
    }
}

// Returns 0 if ID does not exist or if not H2H league.
pub fn get_current_h2h_opponent(endpoints: &FplEndpoints, team_id: u32) -> u32 {
    let current_gw = endpoints
        .game
        .current_event
        .expect("Current event (gw) not present in endpoints when computing properties");

    // The h2hmatch structure uses entry_id as the team identifier
    let team_id = get_team_id_from_entry_id(endpoints, team_id);
    if let Some(league_matches) = &endpoints.details.matches {
        let h2h_match_opt = league_matches.iter().find(|league_match| {
            league_match.event == current_gw
                && (league_match.league_entry_1 == team_id
                    || league_match.league_entry_2 == team_id)
        });
        if let Some(h2h_match) = h2h_match_opt {
            let opponent = if h2h_match.league_entry_1 == team_id {
                h2h_match.league_entry_2
            } else {
                h2h_match.league_entry_1
            };
            return get_entry_id_from_team_id(endpoints, opponent);
        }
    }
    0
}

// Returns 0 if ID does not exist.
pub fn get_team_id_from_entry_id(endpoints: &FplEndpoints, entry_id: u32) -> u32 {
    endpoints
        .details
        .league_entries
        .iter()
        .find(|entry| entry.entry_id == entry_id)
        .map(|entry| entry.id)
        .unwrap_or(0)
}

// Returns 0 if ID does not exist.
pub fn get_entry_id_from_team_id(endpoints: &FplEndpoints, team_id: u32) -> u32 {
    endpoints
        .details
        .league_entries
        .iter()
        .find(|entry| entry.id == team_id)
        .map(|entry| entry.entry_id)
        .unwrap_or(0)
}

pub fn find_static_player(endpoints: &FplEndpoints, player_id: u32) -> Option<&StaticElement> {
    endpoints
        .static_info
        .elements
        .iter()
        .find(|element| element.id == player_id)
}

pub fn find_live_player(endpoints: &FplEndpoints, player_id: u32) -> Option<&LiveElement> {
    endpoints.live.elements.get(player_id.to_string().as_str())
}

fn get_team_info_entry(endpoints: &FplEndpoints, team_id: u32) -> Option<&TeamInfoEntry> {
    endpoints
        .teams_infos
        .get(&team_id)
        .map(|val_res| &val_res.entry)
}

#[cfg(test)]
mod tests {
    use super::*;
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

        let player = find_static_player(&endpoints, 350).unwrap();
        assert_eq!(get_player_full_name(player), "Alisson Becker");
    }
}
