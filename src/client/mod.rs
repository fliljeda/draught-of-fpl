use crate::structs::{Details, Game, Live, StaticInfo, TeamGw, TeamInfo};
use futures::future::join_all;
use reqwest::Client as ReqwestClient;
use serde::de;
use std::collections::HashMap;
use std::error;
use std::fmt;

pub mod paths;

pub const FPL_API_BASE: &str = "https://draft.premierleague.com/api";
pub const DEFAULT_LOCAL_API_BASE: &str = "/fpl/api";

#[derive(Debug, Clone)]
pub enum ClientError {
    Reqwest(String),
    Http(String),
    Local(String),
    Json(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ClientError::Reqwest(msg) => write!(f, "Reqwest lib error: {}", msg),
            ClientError::Http(msg) => write!(f, "HTTP error: {}", msg),
            ClientError::Local(msg) => write!(f, "Local error: {}", msg),
            ClientError::Json(msg) => write!(f, "Json error: {}", msg),
        }
    }
}

impl error::Error for ClientError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        None
    }
}

pub struct Client {
    http_client: ReqwestClient,
    source: Source,
}

// Where the client reads the FPL API from
enum Source {
    Web,
    // A folder laid out like the API's URL paths, e.g. <folder>/game
    Local(String),
}

pub fn deserialize_endpoint_struct<T>(s: &str) -> Result<T, ClientError>
where
    T: de::DeserializeOwned,
{
    serde_json::from_str(s).map_err(|e| ClientError::Json(format!("Found Error: {}", e)))
}

// Basic client methods
impl Client {
    /* Creates and returns a new fpl client */
    pub fn new() -> Result<Client, ClientError> {
        let client_builder = ReqwestClient::builder().timeout(std::time::Duration::from_secs(10));

        let reqwest_client = match client_builder.build() {
            Ok(c) => c,
            Err(e) => {
                return Err(ClientError::Reqwest(
                    format!("Could not create client with reason: {}", e).to_string(),
                ))
            }
        };

        let client = Client {
            http_client: reqwest_client,
            source: Source::Web,
        };

        Ok(client)
    }

    pub fn new_local(local_url: Option<String>) -> Result<Client, ClientError> {
        let mut client = Client::new()?;
        let folder = local_url.unwrap_or_else(|| String::from(DEFAULT_LOCAL_API_BASE));
        client.source = Source::Local(folder);
        Ok(client)
    }

    fn get_base_url(&self) -> &str {
        match &self.source {
            Source::Web => FPL_API_BASE,
            Source::Local(folder) => folder,
        }
    }

    async fn get(&self, path: &str) -> Result<String, ClientError> {
        match self.source {
            Source::Web => self.fetch_web(path).await,
            Source::Local(_) => self.fetch_file(path).await,
        }
    }

    async fn fetch_file(&self, path: &str) -> Result<String, ClientError> {
        tokio::fs::read_to_string(path)
            .await
            .map_err(|e| ClientError::Local(format!("Error reading file {}: {}", path, e)))
    }

    async fn fetch_web(&self, path: &str) -> Result<String, ClientError> {
        tracing::trace!("Fetching {}", path);
        let resp = match self.http_client.get(path).send().await {
            Ok(r) => r,
            Err(e) => {
                return Err(ClientError::Reqwest(format!(
                    "Error with sending request: {}",
                    e
                )))
            }
        };

        verify_error_code(resp.status())?;

        let body = match resp.text().await {
            Ok(b) => b,
            Err(e) => {
                return Err(ClientError::Reqwest(format!(
                    "Error with processing request: {}",
                    e
                )))
            }
        };

        Ok(body)
    }
}

// High level FPL fetch methods
impl Client {
    // Runs the same fetch for every team at once. The results are keyed by team.
    async fn fetch_for_teams<T, F, Fut>(
        &self,
        teams: &[u32],
        fetch: F,
    ) -> HashMap<u32, Result<T, ClientError>>
    where
        F: Fn(u32) -> Fut,
        Fut: std::future::Future<Output = Result<T, ClientError>>,
    {
        let results = join_all(teams.iter().map(|team| fetch(*team))).await;
        teams.iter().copied().zip(results).collect()
    }

    // Fetches an endpoint by its path from paths, and reads the JSON into T
    async fn fetch<T: de::DeserializeOwned>(&self, path: &str) -> Result<T, ClientError> {
        let body = self.fetch_text(path).await?;
        deserialize_endpoint_struct(&body)
    }

    // Fetches an endpoint by its path from paths, and returns the response as it is
    pub async fn fetch_text(&self, path: &str) -> Result<String, ClientError> {
        let url = format!("{}{}", self.get_base_url(), path);
        self.get(&url).await
    }

    /* Fetches from /league/{league_code}/details endpoint */
    pub async fn get_league_details(&self, league_code: u32) -> Result<Details, ClientError> {
        self.fetch(&paths::league_details(league_code)).await
    }

    /* Fetches from /game endpoint */
    pub async fn get_game(&self) -> Result<Game, ClientError> {
        self.fetch(paths::GAME).await
    }

    /* Fetches from /entry/{team}/event/{gw} endpoint */
    pub async fn get_team_gw(&self, team: u32, gw: u32) -> Result<TeamGw, ClientError> {
        self.fetch(&paths::team_gw(team, gw)).await
    }

    pub async fn get_multiple_teams_gw(
        &self,
        teams: &[u32],
        gw: u32,
    ) -> HashMap<u32, Result<TeamGw, ClientError>> {
        self.fetch_for_teams(teams, |team| self.get_team_gw(team, gw))
            .await
    }

    /* Fetches from /entry/{team}/public endpoint */
    pub async fn get_team_info(&self, team: u32) -> Result<TeamInfo, ClientError> {
        self.fetch(&paths::team_info(team)).await
    }

    pub async fn get_multiple_teams_info(
        &self,
        teams: &[u32],
    ) -> HashMap<u32, Result<TeamInfo, ClientError>> {
        self.fetch_for_teams(teams, |team| self.get_team_info(team))
            .await
    }

    /* Fetches from /event/{gw}/live endpoint */
    pub async fn get_gw_points_live(&self, gw: u32) -> Result<Live, ClientError> {
        self.fetch(&paths::live(gw)).await
    }

    /* Fetches from /bootstrap-static endpoint */
    pub async fn get_static(&self) -> Result<StaticInfo, ClientError> {
        self.fetch(paths::BOOTSTRAP_STATIC).await
    }
}

fn verify_error_code(code: reqwest::StatusCode) -> Result<(), ClientError> {
    match code.is_success() {
        true => Ok(()),
        false => Err(ClientError::Http(format!("Received error code: {}", code))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::join;

    #[test]
    fn success_status_is_ok() {
        assert!(verify_error_code(reqwest::StatusCode::OK).is_ok());
    }

    #[test]
    fn error_status_is_an_http_error() {
        let result = verify_error_code(reqwest::StatusCode::FORBIDDEN);

        assert!(matches!(result, Err(ClientError::Http(_))));
    }

    #[test]
    fn invalid_json_is_a_json_error() {
        let result = deserialize_endpoint_struct::<Game>("<html>Forbidden</html>");

        assert!(matches!(result, Err(ClientError::Json(_))));
    }

    #[tokio::test]
    #[ignore] //Expensive
    async fn web_test_client() -> Result<(), ClientError> {
        let client = Client::new().unwrap();
        assert!(matches!(client.source, Source::Web));
        assert_eq!(client.get_base_url(), FPL_API_BASE);

        let game = client.get_game();
        let game2 = client.get_game();

        let (game, game2): (Result<Game, ClientError>, Result<Game, ClientError>) =
            join!(game, game2);

        game?;
        game2?;

        Ok(())
    }
}
