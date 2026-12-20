use std::env;
use std::fs;
use std::time::Duration;

use serde::Deserialize;

use crate::client::Client;

#[derive(Clone, Debug)]
pub struct AppContext {
    pub league_id: u32,
    pub team_ids: Vec<u32>,
    pub fetch_sleep_duration: Duration,
    pub static_info_fetch_freq: Duration,
    // The wait after each request when loading finished gameweeks into the history
    pub history_request_delay: Duration,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AppConfig {
    pub league_id: u32,
    pub local_fetch: Option<bool>,
    pub local_url: Option<String>,
    pub server_port: Option<u16>,
    pub asset_path: Option<String>,
    // Where finished gameweeks are saved. Without it they are fetched again after each restart.
    pub cache_path: Option<String>,
}

impl AppConfig {
    /// Initialize AppConfig from file if provided, otherwise fall back to environment variables
    pub fn initialize(config_file_path: Option<String>) -> AppConfig {
        let config = match config_file_path {
            Some(path) => Self::initialize_from_file(path),
            None => Self::initialize_from_env(),
        };
        tracing::info!("Config used: {:?}", config);
        config
    }

    fn initialize_from_file(config_file_path: String) -> AppConfig {
        let config_file_content = fs::read_to_string(&config_file_path)
            .unwrap_or_else(|_| panic!("Failed to read config file: {}", config_file_path));
        let config: AppConfig = toml::from_str(config_file_content.as_str())
            .expect("Could not parse application config file");
        config
    }

    fn initialize_from_env() -> AppConfig {
        let league_id_str =
            env::var("DOF_LEAGUE_ID").expect("LEAGUE_ID must be set in environment");
        let league_id: u32 = league_id_str
            .parse()
            .expect("DOF_LEAGUE_ID in environment must be a valid u32");

        let local_fetch = match env::var("DOF_LOCAL_FETCH") {
            Ok(val) => match val.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            },
            Err(_) => None,
        };

        let local_url = env::var("DOF_LOCAL_URL").ok();

        let asset_path = env::var("DOF_ASSET_PATH").ok();

        let cache_path = env::var("DOF_CACHE_PATH").ok();

        let server_port = match env::var("DOF_SERVER_PORT") {
            Ok(val) => Some(val.parse().expect("DOF_SERVER_PORT must be a valid u16")),
            Err(_) => None,
        };

        AppConfig {
            league_id,
            local_fetch,
            local_url,
            server_port,
            asset_path,
            cache_path,
        }
    }
}

// None if the game or league details could not be fetched, or the season has not started
pub async fn initialize_app_context(client: &Client, league_id: u32) -> Option<AppContext> {
    let game = match client.get_game().await {
        Ok(game) => game,
        Err(e) => {
            tracing::error!("Could not fetch the game at startup: {}", e);
            return None;
        }
    };
    if game.current_event.is_none() {
        tracing::error!("No current gameweek at startup, the season has not started");
        return None;
    }
    let details = match client.get_league_details(league_id).await {
        Ok(details) => details,
        Err(e) => {
            tracing::error!("Could not fetch the league details at startup: {}", e);
            return None;
        }
    };

    let team_ids = details.league_entries.iter().map(|x| x.entry_id).collect();

    let fetch_sleep_duration = Duration::from_millis(60_000);

    let static_info_fetch_freq = Duration::from_millis(1_800_000);

    let history_request_delay = Duration::from_millis(2_000);

    Some(AppContext {
        league_id,
        team_ids,
        fetch_sleep_duration,
        static_info_fetch_freq,
        history_request_delay,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn failed_fetch_at_startup_gives_no_app_context() {
        // Every fetch fails, because this folder does not exist
        let client = Client::new_local(Some(String::from("does-not-exist"))).unwrap();

        let context = initialize_app_context(&client, 26952).await;

        assert!(context.is_none());
    }
}
