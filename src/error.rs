#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Network: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Lichess: {0}")]
    Api(String),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Illegal move: {0}")]
    Move(String),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
