// Loads finished gameweeks into the history. A finished gameweek never changes, so each one is
// fetched from FPL once and saved in the cache folder, laid out like the API's URL paths (the
// same layout as tests/snapshots). After a restart it is read from there instead.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::de::DeserializeOwned;

use crate::client::{deserialize_endpoint_struct, paths, Client, ClientError};
use crate::storage::history::{Gameweek, History};
use crate::storage::FplEndpoints;

// How often to look for newly finished gameweeks. Looking costs no requests when none are missing.
const CHECK_INTERVAL: Duration = Duration::from_secs(600);

pub async fn history_loader(
    client: Arc<Client>,
    endpoints_lock: Arc<RwLock<Arc<FplEndpoints>>>,
    history_lock: Arc<RwLock<History>>,
    cache_folder: Option<String>,
    request_delay: Duration,
) {
    loop {
        load_missing_gameweeks(
            &client,
            &endpoints_lock,
            &history_lock,
            cache_folder.as_deref().map(Path::new),
            request_delay,
        )
        .await;
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

// Loads every finished gameweek that is not in the history yet, oldest first. If one fails, the
// rest wait for the next check.
pub async fn load_missing_gameweeks(
    client: &Client,
    endpoints_lock: &RwLock<Arc<FplEndpoints>>,
    history_lock: &RwLock<History>,
    cache_folder: Option<&Path>,
    request_delay: Duration,
) {
    // The locks are released before any await
    let endpoints = match endpoints_lock.read() {
        Ok(endpoints) => Arc::clone(&endpoints),
        Err(e) => {
            tracing::error!("Could not read endpoints for the history: {}", e);
            return;
        }
    };
    let missing: Vec<u32> = match history_lock.read() {
        Ok(history) => compute_finished_gameweeks(&endpoints)
            .into_iter()
            .filter(|gw| !history.gameweeks.contains_key(gw))
            .collect(),
        Err(e) => {
            tracing::error!("Could not read the history: {}", e);
            return;
        }
    };
    let teams: Vec<u32> = endpoints
        .details
        .league_entries
        .iter()
        .map(|entry| entry.entry_id)
        .collect();

    for gw in missing {
        tracing::debug!("Loading GW {} into the history", gw);
        let gameweek = match load_gameweek(client, cache_folder, gw, &teams, request_delay).await {
            Ok(gameweek) => gameweek,
            Err(e) => {
                tracing::error!("Could not load GW {} into the history: {}", gw, e);
                return;
            }
        };
        match history_lock.write() {
            Ok(mut history) => {
                history.gameweeks.insert(gw, gameweek);
            }
            Err(e) => {
                tracing::error!("Could not write to the history: {}", e);
                return;
            }
        }
    }
}

// The gameweeks FPL has marked as finished
fn compute_finished_gameweeks(endpoints: &FplEndpoints) -> Vec<u32> {
    endpoints
        .static_info
        .events
        .data
        .iter()
        .filter(|event| event.finished == Some(true))
        .filter_map(|event| event.id)
        .collect()
}

async fn load_gameweek(
    client: &Client,
    cache_folder: Option<&Path>,
    gw: u32,
    teams: &[u32],
    request_delay: Duration,
) -> Result<Gameweek, ClientError> {
    let live = load(client, cache_folder, &paths::live(gw), request_delay).await?;
    let mut teams_gws = HashMap::new();
    for team in teams {
        let path = paths::team_gw(*team, gw);
        let team_gw = load(client, cache_folder, &path, request_delay).await?;
        teams_gws.insert(*team, team_gw);
    }
    Ok(Gameweek { live, teams_gws })
}

// Reads an endpoint from the cache folder if it is saved there. Otherwise fetches it, saves it,
// and waits request_delay so a backfill doesn't send FPL many requests at once.
async fn load<T: DeserializeOwned>(
    client: &Client,
    cache_folder: Option<&Path>,
    path: &str,
    request_delay: Duration,
) -> Result<T, ClientError> {
    let file = cache_folder.map(|folder| folder.join(path.trim_start_matches('/')));

    if let Some(file) = &file {
        if let Ok(text) = tokio::fs::read_to_string(file).await {
            match deserialize_endpoint_struct(&text) {
                Ok(value) => return Ok(value),
                Err(e) => {
                    tracing::warn!("Fetching {} again, the saved file is broken: {}", path, e)
                }
            }
        }
    }

    let text = client.fetch_text(path).await?;
    // Read before saving, so a broken response is never saved
    let value = deserialize_endpoint_struct(&text)?;
    if let Some(file) = &file {
        if let Err(e) = save(file, &text).await {
            tracing::error!("Could not save {} in the cache: {}", path, e);
        }
    }
    tokio::time::sleep(request_delay).await;
    Ok(value)
}

// Writes to a temporary file first and then renames it, so a stop in the middle of writing
// never leaves a half-written file behind
async fn save(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    let temporary = file.with_extension("tmp");
    tokio::fs::write(&temporary, text).await?;
    tokio::fs::rename(&temporary, file).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fetcher, initializer};

    const SNAPSHOT_API: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/snapshots/complete-gw9-before-kickoff/api"
    );

    // The snapshot has GW 1 to 8 finished, and GW 9 is the current gameweek before kickoff
    async fn load_endpoints() -> RwLock<Arc<FplEndpoints>> {
        let client = Client::new_local(Some(String::from(SNAPSHOT_API))).unwrap();
        let context = initializer::initialize_app_context(&client, 26952)
            .await
            .unwrap();
        let endpoints = fetcher::fetch_and_initialize_endpoints(&client, context, &mut None)
            .await
            .unwrap();
        RwLock::new(Arc::new(endpoints))
    }

    #[tokio::test]
    async fn finished_gameweeks_are_loaded_and_the_current_one_is_not() {
        let client = Client::new_local(Some(String::from(SNAPSHOT_API))).unwrap();
        let endpoints = load_endpoints().await;
        let history = RwLock::new(History::default());

        load_missing_gameweeks(&client, &endpoints, &history, None, Duration::ZERO).await;

        let history = history.read().unwrap();
        assert!(history.gameweeks.contains_key(&1));
        assert!(history.gameweeks.contains_key(&2));
        assert!(history.gameweeks.contains_key(&3));
        assert!(history.gameweeks.contains_key(&4));
        assert!(history.gameweeks.contains_key(&5));
        assert!(history.gameweeks.contains_key(&6));
        assert!(history.gameweeks.contains_key(&7));
        assert!(history.gameweeks.contains_key(&8));
        assert!(!history.gameweeks.contains_key(&9));
    }

    #[tokio::test]
    async fn every_team_is_loaded_for_a_gameweek() {
        let client = Client::new_local(Some(String::from(SNAPSHOT_API))).unwrap();
        let endpoints = load_endpoints().await;
        let history = RwLock::new(History::default());

        load_missing_gameweeks(&client, &endpoints, &history, None, Duration::ZERO).await;

        assert_eq!(history.read().unwrap().gameweeks[&3].teams_gws.len(), 6);
    }

    #[tokio::test]
    async fn saved_gameweeks_are_read_from_the_cache_folder_without_fetching() {
        // Every fetch fails, because this folder does not exist
        let client = Client::new_local(Some(String::from("does-not-exist"))).unwrap();
        let endpoints = load_endpoints().await;
        let history = RwLock::new(History::default());
        // The snapshot is laid out like the cache folder
        let cache_folder = Some(Path::new(SNAPSHOT_API));

        load_missing_gameweeks(&client, &endpoints, &history, cache_folder, Duration::ZERO).await;

        let history = history.read().unwrap();
        assert!(history.gameweeks.contains_key(&1));
        assert!(history.gameweeks.contains_key(&8));
    }

    #[tokio::test]
    async fn failed_fetch_leaves_the_gameweek_out_of_the_history() {
        // Every fetch fails, because this folder does not exist
        let client = Client::new_local(Some(String::from("does-not-exist"))).unwrap();
        let endpoints = load_endpoints().await;
        let history = RwLock::new(History::default());

        load_missing_gameweeks(&client, &endpoints, &history, None, Duration::ZERO).await;

        assert!(history.read().unwrap().gameweeks.is_empty());
    }
}
