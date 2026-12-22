use std::sync::{Arc, RwLock};

use axum::{
    extract::Path,
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use clap::Parser;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::set_header::SetResponseHeader;

pub use initializer::AppContext;

use crate::client::Client;
use crate::storage::history::History;
use crate::storage::{FplEndpoints, LeagueTable};

mod client;
mod computer;
mod fetcher;
#[cfg(test)]
mod full_flow_tests;
mod history_loader;
mod initializer;
mod propcomp;
mod statistics;
mod storage;
mod structs;

#[derive(Parser)]
#[command(name = "Draught of FPL")]
#[command(about = "Fantasy Premier League Draft League Proxy Server", long_about = None)]
struct Cli {
    /// Path to configuration file (TOML format). If not provided, uses environment variables.
    #[arg(short = 'f', long)]
    config_source: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    endpoints: Arc<RwLock<Arc<FplEndpoints>>>,
    table: Arc<RwLock<LeagueTable>>,
    history: Arc<RwLock<History>>,
}

// Use four worker threads to make sure the two spawned tasks do not starve the main server task, even if they fail to yield.
#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    // RUST_LOG sets the log level, e.g. RUST_LOG=draught_of_fpl=debug. Without it, INFO.
    let log_filter = tracing_subscriber::EnvFilter::builder()
        .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
        .from_env_lossy();
    tracing_subscriber::fmt().with_env_filter(log_filter).init();
    let cli = Cli::parse();
    let app_config = initializer::AppConfig::initialize(cli.config_source);

    let client = Arc::new(match app_config.local_fetch {
        Some(true) => Client::new_local(app_config.local_url.clone()).unwrap(),
        Some(false) | None => Client::new().unwrap(),
    });

    let league_id = app_config.league_id;

    // The first table needs every endpoint once. Until FPL returns all of them, try again every
    // minute instead of crashing, since nothing restarts the server after a crash.
    // Shared with the fetcher, so it doesn't fetch bootstrap-static again right after startup
    let mut static_info_last_fetch = None;
    let (app_context, endpoints) = loop {
        if let Some(context) = initializer::initialize_app_context(&client, league_id).await {
            let endpoints = fetcher::fetch_and_initialize_endpoints(
                &client,
                context.clone(),
                &mut static_info_last_fetch,
            )
            .await;
            if let Some(endpoints) = endpoints {
                break (context, endpoints);
            }
        }
        tracing::error!("Could not fetch everything needed at startup, trying again in 60 s");
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    };
    let app_context = Arc::new(app_context);

    let table = computer::build_league_table(&endpoints);

    let endpoints = Arc::new(RwLock::new(Arc::new(endpoints)));
    let endpoints_fetch_clone = Arc::clone(&endpoints);
    let endpoints_compute_clone = Arc::clone(&endpoints);

    let table = Arc::new(RwLock::new(table));
    let table_compute_clone = Arc::clone(&table);

    let history = Arc::new(RwLock::new(History::default()));

    let state = AppState {
        endpoints: Arc::clone(&endpoints),
        table: Arc::clone(&table),
        history: Arc::clone(&history),
    };

    // The fetcher signals the computer after each update, so the table is recomputed right away
    let data_updated = Arc::new(tokio::sync::Notify::new());
    if app_config.cache_path.is_none() {
        tracing::info!("No cache_path set, finished gameweeks are fetched again after a restart");
    }
    tokio::spawn(history_loader::history_loader(
        Arc::clone(&client),
        Arc::clone(&endpoints),
        history,
        app_config.cache_path.clone(),
        app_context.history_request_delay,
    ));
    tokio::spawn(fetcher::endpoint_cache_fetcher(
        client,
        endpoints_fetch_clone,
        app_context,
        static_info_last_fetch,
        Arc::clone(&data_updated),
    ));
    tokio::spawn(computer::league_table_computer(
        table_compute_clone,
        endpoints_compute_clone,
        data_updated,
    ));

    let asset_path = app_config
        .asset_path
        .clone()
        .unwrap_or_else(|| "./www/vue".into());
    let app = build_router(state, asset_path);

    let port = app_config.server_port.unwrap_or(8000);
    let serve_addr = format!("0.0.0.0:{port}");
    // Run the server
    tracing::info!("Server running on http://{serve_addr}");
    let listener = tokio::net::TcpListener::bind(serve_addr).await.unwrap();

    axum::serve(listener, app).await.unwrap();
}

// Build the router with CORS middleware
fn build_router(state: AppState, asset_path: String) -> Router {
    // Browsers must check with the server before reusing a cached frontend file, so a deploy
    // shows on the next page load. An unchanged file is answered with "304 Not Modified".
    let frontend = SetResponseHeader::overriding(
        tower_http::services::ServeDir::new(asset_path),
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );
    Router::new()
        .route("/fpl/player/{id}", get(get_player))
        .route("/table", get(get_table))
        .route("/statistics", get(get_statistics))
        .fallback_service(frontend)
        .with_state(state)
        .layer(CorsLayer::permissive())
        // Gzips responses for browsers that accept it, which shrinks /table to under a tenth
        .layer(CompressionLayer::new())
}

async fn get_player(
    State(state): State<AppState>,
    Path(id): Path<u32>,
) -> Result<String, (StatusCode, String)> {
    match state.endpoints.read() {
        Ok(ep) => match ep.static_player(id) {
            Some(player) => {
                let full_name = player.full_name();
                Ok(format!("Player: {} with id {}\n", full_name, id))
            }
            None => Err((StatusCode::NOT_FOUND, format!("No player with id {}\n", id))),
        },
        Err(_) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            String::from("Error reading endpoints"),
        )),
    }
}

// Before frontend files were served with Cache-Control: no-cache, browsers could reuse them
// for days without asking the server, and after a deploy run a mix of old and new files. Every
// page fetches /table as soon as it loads, whichever files it runs, so the first answer to a
// browser empties its cache, and the next page load gets the current files. The cookie makes
// this happen once per browser.
const CACHE_CLEARED_COOKIE: &str = "frontend_cache_cleared=1";

async fn get_table(State(state): State<AppState>, request_headers: HeaderMap) -> Response {
    match state.table.read() {
        Ok(table) => {
            let mut response = Json(&*table).into_response();
            let cache_cleared = request_headers
                .get_all(header::COOKIE)
                .iter()
                .any(|cookies| {
                    cookies
                        .to_str()
                        .unwrap_or("")
                        .contains(CACHE_CLEARED_COOKIE)
                });
            if !cache_cleared {
                let headers = response.headers_mut();
                headers.insert(
                    header::HeaderName::from_static("clear-site-data"),
                    HeaderValue::from_static("\"cache\""),
                );
                headers.insert(
                    header::SET_COOKIE,
                    HeaderValue::from_static(
                        "frontend_cache_cleared=1; Path=/; Max-Age=31536000; SameSite=Lax; HttpOnly",
                    ),
                );
            }
            response
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Error reading league table",
        )
            .into_response(),
    }
}

// Built on each request, since it is only fetched when the statistics view is opened
async fn get_statistics(State(state): State<AppState>) -> Response {
    let (Ok(endpoints), Ok(history)) = (state.endpoints.read(), state.history.read()) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Error reading the data for statistics",
        )
            .into_response();
    };
    Json(statistics::build_statistics(&endpoints, &history)).into_response()
}
