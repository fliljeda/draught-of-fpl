use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct TeamGw {
    pub picks: Vec<Pick>,
    pub subs: Vec<Substitution>,
    //pub entry_history: _, //empty {} in all available endpoints
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Pick {
    pub element: u32,
    pub position: i32,
    pub is_captain: Option<bool>,
    pub is_vice_captain: Option<bool>,
    pub multiplier: Option<i32>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Substitution {
    pub element_in: u32,
    pub element_out: u32,
    pub event: u32,
}
