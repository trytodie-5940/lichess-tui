use serde::Deserialize;
use std::collections::HashMap;
#[derive(Deserialize)]
pub struct Account {
    pub username: String,
    #[serde(default)]
    pub perfs: HashMap<String, Perf>,
}
#[derive(Deserialize)]
pub struct Perf {
    pub rating: u32,
}
#[derive(Deserialize)]
pub struct GameInfo {
    pub id: String,
    // #[serde(default)] — Lichess may omit fields on edge events; a hard
    // requirement here would fail deserialization and drop the whole event.
    #[serde(default)]
    pub color: String,
    pub variant: Option<Variant>,
    pub winner: Option<String>,
}
#[derive(Deserialize)]
pub struct Variant {
    pub key: String,
}
#[derive(Deserialize)]
pub struct Challenge {
    pub id: String,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EventStream {
    GameStart {
        game: GameInfo,
    },
    GameFinish {
        game: GameInfo,
    },
    Challenge {
        challenge: Challenge,
    },
    #[serde(other)]
    Other,
}
#[derive(Default, Deserialize)]
pub struct Player {
    pub name: Option<String>,
    pub rating: Option<u32>,
}
#[derive(Deserialize)]
pub struct State {
    #[serde(default)]
    pub moves: String,
    #[serde(default)]
    pub wtime: u64,
    #[serde(default)]
    pub btime: u64,
    #[serde(default)]
    pub status: String,
    pub winner: Option<String>,
    pub wdraw: Option<bool>,
    pub bdraw: Option<bool>,
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum GameStream {
    GameFull {
        white: Player,
        black: Player,
        #[serde(rename = "initialFen")]
        initial_fen: String,
        state: State,
    },
    GameState(State),
    ChatLine {
        username: String,
        text: String,
    },
    #[serde(other)]
    Other,
}
