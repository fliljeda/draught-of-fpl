// The paths of the FPL API endpoints we use, after the base url. They are only written here, so
// if FPL changes one, this is the one place to change it.

pub const GAME: &str = "/game";

pub const BOOTSTRAP_STATIC: &str = "/bootstrap-static";

pub fn league_details(league_code: u32) -> String {
    format!("/league/{league_code}/details")
}

pub fn team_info(team: u32) -> String {
    format!("/entry/{team}/public")
}

pub fn team_gw(team: u32, gw: u32) -> String {
    format!("/entry/{team}/event/{gw}")
}

pub fn live(gw: u32) -> String {
    format!("/event/{gw}/live")
}
