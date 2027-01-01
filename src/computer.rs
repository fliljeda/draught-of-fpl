use std::collections::HashMap;
use std::convert::TryInto;
use std::sync::{Arc, RwLock};

use tokio::sync::Notify;

use crate::propcomp;
use crate::storage::table::{
    H2HInfo, PlayStatus, Position, ProjectedPointsExplanation, Scoring, TableEntry, TableH2HMatch,
    TablePlayer,
};
use crate::storage::{FplEndpoints, LeagueTable};

// Recomputes the table each time the fetcher signals new data
pub async fn league_table_computer(
    lock: Arc<RwLock<LeagueTable>>,
    endpoints_lock: Arc<RwLock<Arc<FplEndpoints>>>,
    data_updated: Arc<Notify>,
) {
    loop {
        data_updated.notified().await;
        update_league_table(&lock, &endpoints_lock).await;
    }
}

async fn update_league_table(
    lock: &Arc<RwLock<LeagueTable>>,
    endpoints_lock: &Arc<RwLock<Arc<FplEndpoints>>>,
) {
    // Cloning the Arc shares the data instead of copying it
    let endpoints = match endpoints_lock.read() {
        Ok(e) => Arc::clone(&e),
        Err(e) => {
            tracing::error!(
                "Could not grab read lock for endpoints in computer thread, {}",
                e
            );
            return;
        }
    };

    tracing::debug!("Computing new league table");
    // Computing in its own task means a panic only fails this attempt. The previous table
    // stays in place and the next attempt may succeed once the data has been refetched.
    let new_table = match tokio::spawn(async move { build_league_table(&endpoints) }).await {
        Ok(new_table) => new_table,
        Err(e) => {
            tracing::error!(
                "Computing the league table failed, keeping the previous table: {}",
                e
            );
            return;
        }
    };

    match lock.write() {
        Ok(mut t) => {
            tracing::trace!("Grabbed the league table lock");
            *t = new_table;
        }
        Err(e) => {
            tracing::error!("Could not grab write lock for table: {}", e);
        }
    };
}

pub fn build_league_table(endpoints: &FplEndpoints) -> LeagueTable {
    let mut entries = build_league_entries(endpoints);
    entries.sort_by_key(|x| std::cmp::Reverse(x.total_points));

    let matches = build_league_matches(endpoints);
    LeagueTable {
        entries,
        code: propcomp::get_league_id(endpoints),
        name: propcomp::get_league_name(endpoints),
        scoring: propcomp::get_league_scoring(endpoints),
        matches,
    }
}

fn build_league_matches(endpoints: &FplEndpoints) -> Option<HashMap<u32, Vec<TableH2HMatch>>> {
    match endpoints.details.league.scoring {
        Scoring::Classic => None,
        Scoring::H2H => {
            let mut league_matches: HashMap<u32, Vec<TableH2HMatch>> = HashMap::new();
            let n_gameweeks: u32 = endpoints
                .static_info
                .events
                .data
                .len()
                .try_into()
                .unwrap_or(38);
            for gw in 1..(n_gameweeks + 1) {
                let gw_matches = build_gw_league_matches(gw, endpoints);
                league_matches.insert(gw, gw_matches);
            }
            Some(league_matches)
        }
    }
}
fn build_gw_league_matches(gw: u32, endpoints: &FplEndpoints) -> Vec<TableH2HMatch> {
    match &endpoints.details.matches {
        Option::None => Vec::new(),
        Option::Some(league_matches) => league_matches
            .iter()
            .filter(|league_match| league_match.event == gw)
            .map(build_league_match)
            .collect(),
    }
}

fn build_league_match(league_match: &crate::structs::details::H2HMatch) -> TableH2HMatch {
    let gw = league_match.event;
    let league_entry_1 = league_match.league_entry_1;
    let league_entry_2 = league_match.league_entry_2;
    let started = league_match.started;
    let finished = league_match.finished;
    TableH2HMatch {
        gw,
        league_entry_1,
        league_entry_2,
        started,
        finished,
    }
}

fn build_league_entries(endpoints: &FplEndpoints) -> Vec<TableEntry> {
    let entries: Vec<TableEntry> = endpoints
        .details
        .league_entries
        .iter()
        .map(|entry| build_league_entry(endpoints, entry.entry_id))
        .collect();

    entries
}

fn compute_total_points_before_gw(endpoints: &FplEndpoints, entry_id: u32) -> i32 {
    let team_info = endpoints.team_info(entry_id).unwrap();
    team_info.overall_points - team_info.event_points
}

fn build_league_entry(endpoints: &FplEndpoints, entry_id: u32) -> TableEntry {
    let team_code = entry_id;
    let players = build_players(endpoints, entry_id);

    let team_name = propcomp::get_team_name(endpoints, entry_id);

    let gw_points = players
        .iter()
        .filter(|p| p.on_field)
        .map(|p| p.points)
        .sum();

    let gw_projected_points = compute_projected_points(&players);
    let projected_points_explanation = compute_projected_point_explanation(&players);

    let total_points_before_gw = compute_total_points_before_gw(endpoints, entry_id);
    let total_points = total_points_before_gw + gw_points;
    let total_projected_points = total_points_before_gw + gw_projected_points;

    let h2h_info = build_h2h_info(endpoints, entry_id);

    TableEntry {
        team_code,
        team_name,
        total_points,
        total_projected_points,
        gw_points,
        gw_projected_points,
        projected_points_explanation,
        players,
        h2h_info,
    }
}

fn build_h2h_info(endpoints: &FplEndpoints, entry_id: u32) -> Option<H2HInfo> {
    let league_entry_id = propcomp::get_league_entry_id(endpoints, entry_id)?;

    let team_standings = endpoints.standings(league_entry_id)?;

    let points: i32 = team_standings.total;
    let matches_drawn: u32 = team_standings.matches_drawn.unwrap_or(0);
    let matches_lost: u32 = team_standings.matches_lost.unwrap_or(0);
    let matches_won: u32 = team_standings.matches_won.unwrap_or(0);
    let matches_played: u32 = matches_won + matches_drawn + matches_lost;
    // The frontend expects 0 when there is no opponent
    let current_opponent: u32 =
        propcomp::get_current_h2h_opponent(endpoints, entry_id).unwrap_or(0);
    Some(H2HInfo {
        points,
        matches_won,
        matches_played,
        matches_drawn,
        matches_lost,
        current_opponent,
    })
}

fn build_players(endpoints: &FplEndpoints, entry_id: u32) -> Vec<TablePlayer> {
    let mut players = Vec::new();
    let team_entry = endpoints
        .team_gw(entry_id)
        .unwrap_or_else(|| panic!("Could not find team GW info from team {}", entry_id));
    for pick in team_entry.picks.iter() {
        let player_id = pick.element;

        // Look the player up once, then read every value from these. A player missing from the
        // data is left out of the table, so one stale response doesn't stop the whole table.
        let Some(static_player) = endpoints.static_player(player_id) else {
            tracing::warn!(
                "Player {} is not in bootstrap-static, leaving them out",
                player_id
            );
            continue;
        };
        let Some(live_player) = endpoints.live_player(player_id) else {
            tracing::warn!(
                "Player {} is not in the live data, leaving them out",
                player_id
            );
            continue;
        };
        let Some(team) = propcomp::build_player_team(endpoints, static_player) else {
            tracing::warn!(
                "The club of player {} is not in bootstrap-static, leaving them out",
                player_id
            );
            continue;
        };

        let id = player_id;
        let full_name = static_player.full_name();
        let display_name = static_player.web_name.clone();
        let team_pos = Position::from_number(static_player.element_type);
        let points = live_player.stats.total_points;
        let bps = live_player.stats.bps;
        let projected_points =
            propcomp::compute_player_projected_points(endpoints, live_player, player_id);
        let point_sources = propcomp::build_player_point_sources(endpoints, live_player);
        let fixtures = propcomp::build_player_fixtures(endpoints, static_player, live_player);
        let on_field = propcomp::compute_player_is_on_field(pick, team_entry);
        let pick_number = pick.position;
        let has_played = live_player.stats.minutes > 0;
        let fixtures_finished =
            propcomp::compute_player_fixtures_has_finished(endpoints, live_player);
        let has_upcoming_fixtures =
            propcomp::compute_player_has_upcoming_fixtures(endpoints, live_player);
        let news = propcomp::get_player_news(static_player);
        let status = static_player.status;

        let player = TablePlayer {
            id,
            full_name,
            display_name,
            team,
            team_pos,
            points,
            bps,
            projected_points,
            point_sources,
            fixtures,
            on_field,
            pick_number,
            has_played,
            fixtures_finished,
            has_upcoming_fixtures,
            news,
            status,
            play_status: PlayStatus::Unknown,
        };
        players.push(player);
    }
    compute_play_status(&mut players);

    players
}

// Calculates the total number of points for the team
fn compute_projected_points(players: &[TablePlayer]) -> i32 {
    players
        .iter()
        .filter(|p| {
            matches!(
                p.play_status,
                PlayStatus::Playing | PlayStatus::SubbedIn { subbed_with: _ }
            )
        })
        .map(|p| p.projected_points)
        .sum()
}

fn compute_projected_point_explanation(players: &[TablePlayer]) -> Vec<ProjectedPointsExplanation> {
    let mut explanations: Vec<ProjectedPointsExplanation> = Vec::new();
    players
        .iter()
        .filter(|p| {
            matches!(
                p.play_status,
                PlayStatus::Playing | PlayStatus::SubbedIn { subbed_with: _ }
            )
        })
        .for_each(|p| {
            if p.has_played && p.points > 0 {
                let proj_diff = p.projected_points - p.points;
                let bonus_opt = if proj_diff != 0 {
                    Some(proj_diff)
                } else {
                    None
                };

                let subbed_pts_opt = if let PlayStatus::SubbedIn { subbed_with: _ } = p.play_status
                {
                    Some(p.points)
                } else {
                    None
                };

                if bonus_opt.is_some() || subbed_pts_opt.is_some() {
                    let x = ProjectedPointsExplanation {
                        name: p.display_name.clone(),
                        bonus_points: bonus_opt,
                        subbed_points: subbed_pts_opt,
                    };
                    explanations.push(x);
                }
            }
        });
    explanations
}

fn compute_play_status(players: &mut [TablePlayer]) {
    // Sort players by pick_number to ensure bench order
    players.sort_by_key(|p1| p1.pick_number);

    struct Substitution {
        player_in: u32,
        player_out: u32,
    }

    let mut subs: Vec<Substitution> = Vec::new();

    // First pass: Set initial statuses
    for player in players.iter_mut() {
        if player.on_field && (player.has_played || !player.fixtures_finished) {
            player.play_status = PlayStatus::Playing;
        }
        if !player.on_field {
            player.play_status = PlayStatus::Benched;
        }
    }

    // Handle goalkeeper substitutions first
    for player in players
        .iter()
        .filter(|p| p.on_field && p.team_pos == Position::Gk)
    {
        if !player.has_played && player.fixtures_finished {
            if let Some(other_gk) = players
                .iter()
                .find(|p| p.team_pos == Position::Gk && p.id != player.id)
            {
                if other_gk.has_played || other_gk.has_upcoming_fixtures {
                    subs.push(Substitution {
                        player_in: other_gk.id,
                        player_out: player.id,
                    });
                }
            }
        }
    }

    // First priority: Ensure minimum position requirements
    let position_requirements = [(Position::Def, 3), (Position::Mid, 2), (Position::Fwd, 1)]; // (position, min_required)

    for (pos, min_required) in position_requirements.iter() {
        // Check if we need more players in this position
        let current_playing = players
            .iter()
            .filter(|p| {
                p.team_pos == *pos
                    && (p.play_status == PlayStatus::Playing
                        || matches!(p.play_status, PlayStatus::SubbedIn { .. }))
            })
            .count();

        if current_playing < *min_required {
            // Find non-playing players in this position
            let non_playing = players
                .iter()
                .filter(|p| {
                    p.on_field && p.team_pos == *pos && !p.has_played && p.fixtures_finished
                })
                .collect::<Vec<_>>();

            // Find available bench players in this position
            let bench_players = players
                .iter()
                .filter(|p| {
                    !p.on_field
                        && p.team_pos == *pos
                        && (p.has_played || !p.fixtures_finished)
                        && !subs
                            .iter()
                            .any(|s| s.player_in == p.id || s.player_out == p.id)
                })
                .collect::<Vec<_>>();

            // Make necessary substitutions
            for (i, non_playing_player) in non_playing
                .iter()
                .take(*min_required - current_playing)
                .enumerate()
            {
                if let Some(bench_player) = bench_players.get(i) {
                    subs.push(Substitution {
                        player_in: bench_player.id,
                        player_out: non_playing_player.id,
                    });
                }
            }
        }
    }

    // Include substitutions planned above when checking the playing statuses. The second pass
    // must not fill spots while a position minimum is still unmet.
    let playing_after_first_pass = |player: &TablePlayer| {
        let subbed_out = subs.iter().any(|sub| sub.player_out == player.id);
        let subbed_in = subs.iter().any(|sub| sub.player_in == player.id);
        !subbed_out
            && (subbed_in
                || player.play_status == PlayStatus::Playing
                || matches!(player.play_status, PlayStatus::SubbedIn { .. }))
    };
    let minimum_position_requirements_met =
        position_requirements.iter().all(|(pos, min_required)| {
            players
                .iter()
                .filter(|player| player.team_pos == *pos && playing_after_first_pass(player))
                .count()
                >= *min_required
        });

    // Second priority: Fill remaining spots up to 11 players
    // Only process this after minimum position requirements are met
    let playing_outfield_count = players
        .iter()
        .filter(|player| player.team_pos != Position::Gk && playing_after_first_pass(player))
        .count();

    if playing_outfield_count < 10 && minimum_position_requirements_met {
        // collect candidate IDs first so we don't borrow `subs` inside iterator closures
        let benched_candidates: Vec<u32> = players
            .iter()
            .filter(|p| {
                let not_already_in_sub_list = !subs
                    .iter()
                    .any(|s| s.player_in == p.id || s.player_out == p.id);
                let played_or_will_play = p.has_played || !p.fixtures_finished;

                p.selected_on_bench()
                    && !p.on_field
                    && p.team_pos != Position::Gk
                    && played_or_will_play
                    && not_already_in_sub_list
            })
            .map(|p| p.id)
            .collect();

        // collect non-playing on-field outfield player IDs that could be subbed off. The
        // goalkeeper can only be replaced by the bench goalkeeper, which is handled above.
        let mut available_non_playing_ids: Vec<u32> = players
            .iter()
            .filter(|p| {
                p.on_field
                    && p.team_pos != Position::Gk
                    && !p.has_played
                    && p.fixtures_finished
                    && !subs.iter().any(|s| s.player_out == p.id)
            })
            .map(|p| p.id)
            .collect();

        for benched_id in benched_candidates {
            // skip if this benched player is already involved in a planned sub
            if subs
                .iter()
                .any(|s| s.player_in == benched_id || s.player_out == benched_id)
            {
                continue;
            }

            // find a non-playing player not already targeted by a sub
            if let Some(idx) = available_non_playing_ids
                .iter()
                .position(|np_id| !subs.iter().any(|s| s.player_out == *np_id))
            {
                let non_playing_id = available_non_playing_ids.remove(idx);
                subs.push(Substitution {
                    player_in: benched_id,
                    player_out: non_playing_id,
                });
            } else {
                // no suitable non-playing player left
                break;
            }
        }
    }

    // Apply all substitutions
    for sub in subs {
        if let Some(p) = players.iter_mut().find(|p| p.id == sub.player_in) {
            p.play_status = PlayStatus::SubbedIn {
                subbed_with: sub.player_out,
            };
        }
        if let Some(p) = players.iter_mut().find(|p| p.id == sub.player_out) {
            p.play_status = PlayStatus::SubbedOff {
                subbed_with: sub.player_in,
            };
        }
    }

    // Set remaining unknown statuses
    for p in players
        .iter_mut()
        .filter(|p| p.play_status == PlayStatus::Unknown)
    {
        p.play_status = PlayStatus::Playing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Client;
    use crate::{fetcher, initializer};

    async fn load_endpoints(snapshot: &str) -> FplEndpoints {
        let root = env!("CARGO_MANIFEST_DIR");
        let api = format!("{root}/tests/snapshots/{snapshot}/api");
        let client = Client::new_local(Some(api)).unwrap();
        let context = initializer::initialize_app_context(&client, 26952)
            .await
            .unwrap();
        fetcher::fetch_and_initialize_endpoints(&client, context, &mut None)
            .await
            .unwrap()
    }

    fn team<'a>(table: &'a LeagueTable, team_name: &str) -> &'a TableEntry {
        table
            .entries
            .iter()
            .find(|entry| entry.team_name == team_name)
            .unwrap()
    }

    #[tokio::test]
    async fn player_missing_from_static_data_is_left_out_of_their_team() {
        let mut endpoints = load_endpoints("2026-10-31-gw8-finished-gw").await;
        // A.Becker (350) is Team 02's goalkeeper
        endpoints
            .static_info
            .elements
            .retain(|player| player.id != 350);

        let table = build_league_table(&endpoints);

        assert_eq!(team(&table, "Team 02").players.len(), 14);
        assert!(!team(&table, "Team 02").players.iter().any(|p| p.id == 350));
        assert_eq!(team(&table, "Team 01").players.len(), 15);
    }

    #[tokio::test]
    async fn player_missing_from_live_data_is_left_out_of_their_team() {
        let mut endpoints = load_endpoints("2026-10-31-gw8-finished-gw").await;
        endpoints.live.elements.remove(&350);

        let table = build_league_table(&endpoints);

        assert_eq!(team(&table, "Team 02").players.len(), 14);
        assert!(!team(&table, "Team 02").players.iter().any(|p| p.id == 350));
        assert_eq!(team(&table, "Team 01").players.len(), 15);
    }

    #[tokio::test]
    async fn only_two_defenders_do_not_substitute_ndiaye_for_gvardiol() {
        let endpoints = load_endpoints("2027-01-01-only-2-defenders-no-sub").await;
        let table = build_league_table(&endpoints);
        let players = &team(&table, "Team 01").players;
        let ndiaye = players
            .iter()
            .find(|player| player.display_name == "Ndiaye")
            .unwrap();
        let gvardiol = players
            .iter()
            .find(|player| player.display_name == "Gvardiol")
            .unwrap();

        assert_eq!(ndiaye.play_status, PlayStatus::Benched);
        assert_eq!(gvardiol.play_status, PlayStatus::Playing);
    }

    #[tokio::test]
    async fn table_is_recomputed_when_the_fetcher_signals_new_data() {
        let endpoints = load_endpoints("2026-10-31-gw8-finished-gw").await;
        let table_lock = Arc::new(RwLock::new(build_league_table(&endpoints)));
        let mut new_endpoints = endpoints;
        new_endpoints.details.league.name = String::from("New name");
        let endpoints_lock = Arc::new(RwLock::new(Arc::new(new_endpoints)));
        let data_updated = Arc::new(Notify::new());

        tokio::spawn(league_table_computer(
            Arc::clone(&table_lock),
            Arc::clone(&endpoints_lock),
            Arc::clone(&data_updated),
        ));
        assert_eq!(table_lock.read().unwrap().name, "Test League");

        data_updated.notify_one();
        // Waits up to a second for the computer to pick it up
        for _ in 0..100 {
            if table_lock.read().unwrap().name == "New name" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(table_lock.read().unwrap().name, "New name");
    }

    #[tokio::test]
    async fn panic_while_computing_keeps_the_previous_table_and_the_next_attempt_works() {
        let good_endpoints = load_endpoints("2026-10-31-gw8-finished-gw").await;
        let table = build_league_table(&good_endpoints);
        let table_lock = Arc::new(RwLock::new(table));

        // Players missing from bootstrap-static make computing panic
        let mut broken_endpoints = good_endpoints.clone();
        broken_endpoints.static_info.elements.clear();
        let endpoints_lock = Arc::new(RwLock::new(Arc::new(broken_endpoints)));

        update_league_table(&table_lock, &endpoints_lock).await;
        assert_eq!(table_lock.read().unwrap().name, "Test League");
        assert_eq!(table_lock.read().unwrap().entries.len(), 6);

        // The data is good again on the next fetch
        let mut new_endpoints = good_endpoints;
        new_endpoints.details.league.name = String::from("New name");
        *endpoints_lock.write().unwrap() = Arc::new(new_endpoints);

        update_league_table(&table_lock, &endpoints_lock).await;
        assert_eq!(table_lock.read().unwrap().name, "New name");
    }
}

// Hand-written tests of the auto-sub projection, for cases no snapshot covers.
// Players are numbered by their pick: 1 is the goalkeeper, 2–11 the rest of the XI,
// 12 the bench goalkeeper and 13–15 the outfield bench in priority order.
#[cfg(test)]
mod play_status_tests {
    use super::*;
    use crate::storage::table::{InjuryStatus, TableTeam};

    // A player who has played, in the given pick and position
    fn player(pick: i32, team_pos: Position) -> TablePlayer {
        TablePlayer {
            id: pick as u32,
            full_name: format!("Player {pick}"),
            display_name: format!("Player {pick}"),
            team: TableTeam {
                id: 1,
                name: String::from("Club"),
                short_name: String::from("CLB"),
                code: 1,
                shirt_url: String::new(),
                gk_shirt_url: String::new(),
            },
            team_pos,
            points: 2,
            bps: 10,
            projected_points: 2,
            point_sources: Vec::new(),
            fixtures: Vec::new(),
            on_field: pick <= 11,
            pick_number: pick,
            has_played: true,
            fixtures_finished: true,
            has_upcoming_fixtures: false,
            status: InjuryStatus::Available,
            news: None,
            play_status: PlayStatus::Unknown,
        }
    }

    // A 4-4-2 where everyone played: GK, 2–5 DEF, 6–9 MID, 10–11 FWD, then a bench of
    // 12 GK, 13 DEF, 14 MID and 15 FWD
    fn team_where_everyone_played() -> Vec<TablePlayer> {
        let positions = [
            Position::Gk,
            Position::Def,
            Position::Def,
            Position::Def,
            Position::Def,
            Position::Mid,
            Position::Mid,
            Position::Mid,
            Position::Mid,
            Position::Fwd,
            Position::Fwd,
            Position::Gk,
            Position::Def,
            Position::Mid,
            Position::Fwd,
        ];
        positions
            .into_iter()
            .enumerate()
            .map(|(i, team_pos)| player(i as i32 + 1, team_pos))
            .collect()
    }

    fn pick(players: &mut [TablePlayer], pick: i32) -> &mut TablePlayer {
        players.iter_mut().find(|p| p.pick_number == pick).unwrap()
    }

    // The player's match is over and they got no minutes
    fn did_not_play(players: &mut [TablePlayer], pick_number: i32) {
        let player = pick(players, pick_number);
        player.has_played = false;
        player.fixtures_finished = true;
        player.has_upcoming_fixtures = false;
    }

    // The player's match hasn't started yet
    fn match_still_to_come(players: &mut [TablePlayer], pick_number: i32) {
        let player = pick(players, pick_number);
        player.has_played = false;
        player.fixtures_finished = false;
        player.has_upcoming_fixtures = true;
    }

    fn status(players: &[TablePlayer], pick: i32) -> &PlayStatus {
        &players
            .iter()
            .find(|p| p.pick_number == pick)
            .unwrap()
            .play_status
    }

    #[test]
    fn nobody_is_subbed_when_the_whole_xi_played() {
        let mut players = team_where_everyone_played();

        compute_play_status(&mut players);

        assert_eq!(status(&players, 1), &PlayStatus::Playing);
        assert_eq!(status(&players, 10), &PlayStatus::Playing);
        assert_eq!(status(&players, 11), &PlayStatus::Playing);
        assert_eq!(status(&players, 12), &PlayStatus::Benched);
        assert_eq!(status(&players, 13), &PlayStatus::Benched);
        assert_eq!(status(&players, 14), &PlayStatus::Benched);
        assert_eq!(status(&players, 15), &PlayStatus::Benched);
    }

    #[test]
    fn starter_who_did_not_play_is_replaced_by_the_first_bench_player() {
        let mut players = team_where_everyone_played();
        // A forward
        did_not_play(&mut players, 10);

        compute_play_status(&mut players);

        assert_eq!(
            status(&players, 10),
            &PlayStatus::SubbedOff { subbed_with: 13 }
        );
        assert_eq!(
            status(&players, 13),
            &PlayStatus::SubbedIn { subbed_with: 10 }
        );
        assert_eq!(status(&players, 14), &PlayStatus::Benched);
        assert_eq!(status(&players, 15), &PlayStatus::Benched);
    }

    #[test]
    fn starter_whose_match_is_still_to_come_stays_in() {
        let mut players = team_where_everyone_played();
        // A forward
        match_still_to_come(&mut players, 10);

        compute_play_status(&mut players);

        assert_eq!(status(&players, 10), &PlayStatus::Playing);
        assert_eq!(status(&players, 13), &PlayStatus::Benched);
    }

    #[test]
    fn bench_player_who_did_not_play_is_skipped() {
        let mut players = team_where_everyone_played();
        // A forward, and the first bench player
        did_not_play(&mut players, 10);
        did_not_play(&mut players, 13);

        compute_play_status(&mut players);

        assert_eq!(
            status(&players, 10),
            &PlayStatus::SubbedOff { subbed_with: 14 }
        );
        assert_eq!(status(&players, 13), &PlayStatus::Benched);
        assert_eq!(
            status(&players, 14),
            &PlayStatus::SubbedIn { subbed_with: 10 }
        );
    }

    #[test]
    fn goalkeeper_is_replaced_by_the_bench_goalkeeper() {
        let mut players = team_where_everyone_played();
        did_not_play(&mut players, 1);

        compute_play_status(&mut players);

        assert_eq!(
            status(&players, 1),
            &PlayStatus::SubbedOff { subbed_with: 12 }
        );
        assert_eq!(
            status(&players, 12),
            &PlayStatus::SubbedIn { subbed_with: 1 }
        );
        assert_eq!(status(&players, 13), &PlayStatus::Benched);
    }

    // A 3-5-2 whose bench has a midfielder before a defender
    #[test]
    fn a_defender_comes_in_to_keep_three_defenders() {
        let mut players = team_where_everyone_played();
        pick(&mut players, 5).team_pos = Position::Mid;
        pick(&mut players, 13).team_pos = Position::Mid;
        pick(&mut players, 14).team_pos = Position::Def;
        // One of the three defenders
        did_not_play(&mut players, 2);

        compute_play_status(&mut players);

        assert_eq!(
            status(&players, 2),
            &PlayStatus::SubbedOff { subbed_with: 14 }
        );
        assert_eq!(status(&players, 13), &PlayStatus::Benched);
        assert_eq!(
            status(&players, 14),
            &PlayStatus::SubbedIn { subbed_with: 2 }
        );
    }

    // In a double gameweek, fixtures_finished stays false until both matches are over
    #[test]
    fn starter_with_a_second_match_still_to_come_stays_in() {
        let mut players = team_where_everyone_played();
        let forward = pick(&mut players, 10);
        // No minutes in the first match, the second still to come
        forward.has_played = false;
        forward.fixtures_finished = false;
        forward.has_upcoming_fixtures = true;

        compute_play_status(&mut players);

        assert_eq!(status(&players, 10), &PlayStatus::Playing);
        assert_eq!(status(&players, 13), &PlayStatus::Benched);
    }

    // In a blank gameweek the player has no fixtures, so they count as finished with no minutes
    #[test]
    fn starter_with_no_match_this_gameweek_is_replaced() {
        let mut players = team_where_everyone_played();
        let forward = pick(&mut players, 10);
        forward.fixtures = Vec::new();
        forward.has_played = false;
        forward.fixtures_finished = true;
        forward.has_upcoming_fixtures = false;

        compute_play_status(&mut players);

        assert_eq!(
            status(&players, 10),
            &PlayStatus::SubbedOff { subbed_with: 13 }
        );
        assert_eq!(
            status(&players, 13),
            &PlayStatus::SubbedIn { subbed_with: 10 }
        );
    }

    // FPL only lets the bench goalkeeper replace the goalkeeper. If that isn't possible, the
    // goalkeeper stays in with 0 points and the bench is used for the outfield players.
    #[test]
    fn outfield_bench_player_never_replaces_the_goalkeeper() {
        let mut players = team_where_everyone_played();
        did_not_play(&mut players, 1);
        did_not_play(&mut players, 12);
        // A forward
        did_not_play(&mut players, 10);

        compute_play_status(&mut players);

        assert_eq!(status(&players, 1), &PlayStatus::Playing);
        assert_eq!(status(&players, 12), &PlayStatus::Benched);
        assert_eq!(
            status(&players, 10),
            &PlayStatus::SubbedOff { subbed_with: 13 }
        );
        assert_eq!(
            status(&players, 13),
            &PlayStatus::SubbedIn { subbed_with: 10 }
        );
        assert_eq!(status(&players, 14), &PlayStatus::Benched);
    }
}
