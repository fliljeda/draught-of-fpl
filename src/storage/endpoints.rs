use crate::structs;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct FplEndpoints {
    pub details: structs::Details,
    pub game: structs::Game,
    pub live: structs::Live,
    pub static_info: structs::StaticInfo,
    pub teams_gws: HashMap<u32, structs::TeamGw>,
    pub teams_infos: HashMap<u32, structs::TeamInfo>,
}

#[derive(Debug, Clone)]
pub struct FplEndpointsUpdate {
    pub details: Option<structs::Details>,
    pub game: Option<structs::Game>,
    pub live: Option<structs::Live>,
    pub static_info: Option<structs::StaticInfo>,
    pub teams_gws: HashMap<u32, Option<structs::TeamGw>>,
    pub teams_infos: HashMap<u32, Option<structs::TeamInfo>>,
}

impl FplEndpoints {
    // None if any endpoint is missing, since the first table needs all of them
    pub fn initialize_from_update(update: FplEndpointsUpdate) -> Option<FplEndpoints> {
        let FplEndpointsUpdate {
            details,
            game,
            live,
            static_info,
            teams_gws,
            teams_infos,
        } = update;

        let details = details?;
        let game = game?;
        let live = live?;
        let static_info = static_info?;

        let mut new_teams_gws: HashMap<u32, structs::TeamGw> = HashMap::new();
        for (key, val) in teams_gws {
            new_teams_gws.insert(key, val?);
        }

        let mut new_teams_infos: HashMap<u32, structs::TeamInfo> = HashMap::new();
        for (key, val) in teams_infos {
            new_teams_infos.insert(key, val?);
        }

        Some(FplEndpoints {
            details,
            game,
            live,
            static_info,
            teams_gws: new_teams_gws,
            teams_infos: new_teams_infos,
        })
    }

    pub fn update(&mut self, other: FplEndpointsUpdate) {
        let FplEndpointsUpdate {
            details,
            game,
            live,
            static_info,
            teams_gws,
            teams_infos,
        } = other;

        if let Some(game) = game {
            self.game = game
        }

        if let Some(live) = live {
            self.live = live;
        }

        if let Some(details) = details {
            self.details = details;
        }

        if let Some(static_info) = static_info {
            self.static_info = static_info;
        }

        for (team_id, team_gw) in teams_gws.into_iter() {
            if let Some(team_gw) = team_gw {
                self.teams_gws.insert(team_id, team_gw);
            }
        }

        for (team_id, team_info) in teams_infos.into_iter() {
            if let Some(team_info) = team_info {
                self.teams_infos.insert(team_id, team_info);
            }
        }
    }
}

// Lookups by id. Each returns None when the id is not in the data.
impl FplEndpoints {
    // A player from bootstrap-static
    pub fn static_player(&self, player_id: u32) -> Option<&structs::staticinfo::Element> {
        self.static_info
            .elements
            .iter()
            .find(|player| player.id == player_id)
    }

    // A player's live data for the current gameweek
    pub fn live_player(&self, player_id: u32) -> Option<&structs::live::Element> {
        self.live.elements.get(&player_id.to_string())
    }

    // A Premier League club from bootstrap-static
    pub fn club(&self, club_id: u32) -> Option<&structs::staticinfo::Team> {
        self.static_info
            .teams
            .iter()
            .find(|club| club.id == club_id)
    }

    // A league team's info from /entry/{entry_id}/public
    pub fn team_info(&self, entry_id: u32) -> Option<&structs::teaminfo::Entry> {
        self.teams_infos.get(&entry_id).map(|info| &info.entry)
    }

    // A league team's picks and subs for the current gameweek
    pub fn team_gw(&self, entry_id: u32) -> Option<&structs::TeamGw> {
        self.teams_gws.get(&entry_id)
    }

    // A league team by its entry_id, the id used in /entry/... URLs
    pub fn league_entry(&self, entry_id: u32) -> Option<&structs::details::LeagueEntry> {
        self.details
            .league_entries
            .iter()
            .find(|entry| entry.entry_id == entry_id)
    }

    // A league team by its league entry id, the id used in standings and H2H matches
    pub fn league_entry_by_id(
        &self,
        league_entry_id: u32,
    ) -> Option<&structs::details::LeagueEntry> {
        self.details
            .league_entries
            .iter()
            .find(|entry| entry.id == league_entry_id)
    }

    // A league team's standings, by its league entry id
    pub fn standings(&self, league_entry_id: u32) -> Option<&structs::details::TeamStandings> {
        self.details
            .standings
            .iter()
            .find(|standings| standings.league_entry == league_entry_id)
    }

    // A fixture of the current gameweek, from the live data
    pub fn live_fixture(&self, fixture_id: u32) -> Option<&structs::live::Fixture> {
        self.live
            .fixtures
            .iter()
            .find(|fixture| fixture.id == fixture_id)
    }

    // The current gameweek, None before the season starts
    pub fn current_gw(&self) -> Option<u32> {
        self.game.current_event
    }
}
