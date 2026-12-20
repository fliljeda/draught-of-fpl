use std::collections::HashMap;
use std::ops::Deref;
use std::sync::{Arc, RwLock};

use std::time;
use tokio::sync::Notify;

use futures::join;

use crate::client::{Client, ClientError};
use crate::storage::endpoints::FplEndpointsUpdate;
use crate::storage::FplEndpoints;
use crate::structs::*;

pub async fn endpoint_cache_fetcher(
    client: Arc<Client>,
    endpoints_lock: Arc<RwLock<Arc<FplEndpoints>>>,
    context: Arc<crate::AppContext>,
    mut static_info_last_fetch: Option<time::Instant>,
    data_updated: Arc<Notify>,
) {
    loop {
        let app_context = context.deref().clone();
        let fetch_sleep_duration = app_context.fetch_sleep_duration;

        {
            tracing::trace!(
                "Sleeping fetcher thread for {} ms",
                fetch_sleep_duration.as_millis()
            );
            tokio::time::sleep(fetch_sleep_duration).await;
        }

        tracing::debug!("Fetching new endpoints");
        // Fetching in its own task means a panic only fails this cycle. The current data stays
        // in place and the next cycle runs as normal.
        let cycle_client = Arc::clone(&client);
        let mut last_fetch = static_info_last_fetch;
        let fetch = tokio::spawn(async move {
            let new = fetch_new_endpoints(&cycle_client, app_context, &mut last_fetch).await;
            (new, last_fetch)
        });
        let new = match fetch.await {
            Ok((new, last_fetch)) => {
                static_info_last_fetch = last_fetch;
                new
            }
            Err(e) => {
                tracing::error!("Fetching endpoints failed, keeping the current data: {}", e);
                continue;
            }
        };

        match endpoints_lock.write() {
            Ok(mut t) => {
                tracing::trace!("Grabbed the lock");
                // Copies the data first only if the computer is still using the old version
                Arc::make_mut(&mut t).update(new);
                // Tells the computer to recompute the table now
                data_updated.notify_one();
            }
            Err(e) => {
                tracing::error!("Could not grab write lock for endpoints: {}", e);
            }
        };
    }
}

fn handle_error_into_option<T>(res: Result<T, ClientError>) -> Option<T> {
    let the_type = std::any::type_name::<T>();
    match res {
        Ok(x) => Some(x),
        Err(e) => {
            tracing::error!("Error retrieving {}: {}", the_type, e);
            None
        }
    }
}

// None if anything needed for the first table could not be fetched
pub async fn fetch_and_initialize_endpoints(
    client: &Client,
    context: crate::AppContext,
    static_info_last_fetch: &mut Option<time::Instant>,
) -> Option<FplEndpoints> {
    let endpoints = fetch_new_endpoints(client, context, static_info_last_fetch).await;

    FplEndpoints::initialize_from_update(endpoints)
}

pub async fn fetch_new_endpoints(
    client: &Client,
    context: crate::AppContext,
    static_info_last_fetch: &mut Option<time::Instant>,
) -> FplEndpointsUpdate {
    let league_code = context.league_id;

    let game = fetch_with_retries("Game", || client.get_game());
    let details = fetch_with_retries("Details", || client.get_league_details(league_code));
    let (game, details): (Option<Game>, Option<Details>) = join!(game, details);

    // Fetch data for the league's teams as they are now, so a team that joins mid-season is
    // included. If the details could not be fetched, use the teams from startup.
    let teams: Vec<u32> = match &details {
        Some(details) => details.league_entries.iter().map(|e| e.entry_id).collect(),
        None => context.team_ids,
    };

    // Without the current GW we don't know which live data and picks to fetch. Skipping them
    // keeps the ones we already have.
    let gw = game.as_ref().and_then(|game| game.current_event);
    if gw.is_none() {
        tracing::error!("Did not find the current GW in fetch, skipping live data and picks");
    }

    // Start http_calls
    let team_infos_res = client.get_multiple_teams_info(&teams);

    // Handle static because we don't need to update the endpoint too often
    let static_info = match static_info_last_fetch {
        Some(i) if i.elapsed() < context.static_info_fetch_freq => None,
        _ => {
            tracing::debug!("Fetching static info");
            let static_info = handle_error_into_option(client.get_static().await);
            // Only a successful fetch waits for the next refresh. A failed one retries next cycle.
            if static_info.is_some() {
                *static_info_last_fetch = Some(time::Instant::now());
            }
            static_info
        }
    };

    // Handle results when returned
    let live = match gw {
        Some(gw) => handle_error_into_option(client.get_gw_points_live(gw).await),
        None => None,
    };
    let team_gws_res = match gw {
        Some(gw) => client.get_multiple_teams_gw(&teams, gw).await,
        None => HashMap::new(),
    };
    let team_infos_res = team_infos_res.await;

    // Convert hashmaps to use options in finalized result
    let mut team_gws: HashMap<u32, Option<TeamGw>> = HashMap::new();
    for (team, res) in team_gws_res.into_iter() {
        team_gws.insert(team, handle_error_into_option(res));
    }

    let mut team_infos: HashMap<u32, Option<TeamInfo>> = HashMap::new();
    for (team, res) in team_infos_res.into_iter() {
        team_infos.insert(team, handle_error_into_option(res));
    }

    FplEndpointsUpdate {
        details,
        static_info,
        game,
        teams_infos: team_infos,
        teams_gws: team_gws,
        live,
    }
}

// Tries a fetch up to 3 times, 1 second apart, and logs the last error if all of them fail
async fn fetch_with_retries<T, F, Fut>(name: &str, fetch: F) -> Option<T>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = Result<T, ClientError>>,
{
    let tries = 3;
    for attempt in 1..=tries {
        match fetch().await {
            Ok(value) => return Some(value),
            Err(e) if attempt == tries => {
                tracing::error!("Error fetching {} after {} tries: {}", name, tries, e);
            }
            Err(_) => tokio::time::sleep(time::Duration::from_secs(1)).await,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn test_context() -> crate::AppContext {
        crate::AppContext {
            league_id: 26952,
            team_ids: vec![138589],
            fetch_sleep_duration: Duration::from_secs(60),
            static_info_fetch_freq: Duration::from_secs(1800),
            history_request_delay: Duration::ZERO,
        }
    }

    #[tokio::test]
    async fn failed_game_fetch_does_not_try_to_fetch_picks() {
        // Every fetch fails, because this folder does not exist
        let client = Client::new_local(Some(String::from("does-not-exist"))).unwrap();

        let update = fetch_new_endpoints(&client, test_context(), &mut None).await;

        assert!(update.game.is_none());
        // A fallback to GW 1 would leave a failed entry for this team here
        assert!(update.teams_gws.is_empty());
    }

    #[tokio::test]
    async fn failed_fetch_at_startup_gives_no_endpoints() {
        // Every fetch fails, because this folder does not exist
        let client = Client::new_local(Some(String::from("does-not-exist"))).unwrap();

        let endpoints = fetch_and_initialize_endpoints(&client, test_context(), &mut None).await;

        assert!(endpoints.is_none());
    }

    #[tokio::test]
    async fn teams_are_taken_from_the_latest_league_details() {
        let api = format!(
            "{}/tests/snapshots/2026-10-31-gw8-finished-gw/api",
            env!("CARGO_MANIFEST_DIR")
        );
        let client = Client::new_local(Some(api)).unwrap();
        // As if the league had no teams at startup
        let mut context = test_context();
        context.team_ids = vec![];

        let update = fetch_new_endpoints(&client, context, &mut None).await;

        // The league details in the snapshot have 6 teams
        assert_eq!(update.teams_gws.len(), 6);
        assert_eq!(update.teams_infos.len(), 6);
    }

    #[tokio::test]
    async fn failed_static_fetch_does_not_count_as_the_last_fetch() {
        // Every fetch fails, because this folder does not exist
        let client = Client::new_local(Some(String::from("does-not-exist"))).unwrap();
        let mut last_fetch = None;

        fetch_new_endpoints(&client, test_context(), &mut last_fetch).await;

        assert!(last_fetch.is_none());
    }

    #[tokio::test]
    async fn successful_static_fetch_counts_as_the_last_fetch() {
        let api = format!(
            "{}/tests/snapshots/2026-10-31-gw8-finished-gw/api",
            env!("CARGO_MANIFEST_DIR")
        );
        let client = Client::new_local(Some(api)).unwrap();
        let mut last_fetch = None;

        fetch_new_endpoints(&client, test_context(), &mut last_fetch).await;

        assert!(last_fetch.is_some());
    }
}
