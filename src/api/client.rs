use super::*;
use crate::{
    error::{Error, Result},
    event::{Msg, Tx},
};
use futures_util::{StreamExt, TryStreamExt};
use reqwest::{Client, RequestBuilder, Response};
use std::sync::Arc;
use tokio::{
    sync::Mutex,
    task::JoinHandle,
    time::{sleep, timeout, Duration, Instant},
};
use tokio_util::{
    codec::{FramedRead, LinesCodec},
    io::StreamReader,
};
const BASE: &str = "https://lichess.org/api";
#[derive(Clone)]
pub struct Api {
    http: Client,
    token: Arc<str>,
    gate: Arc<Mutex<Instant>>,
}
impl Api {
    pub fn new(token: String) -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .user_agent("lichess-tui/1.0")
                .connect_timeout(Duration::from_secs(10))
                .build()?,
            token: token.into(),
            gate: Arc::new(Mutex::new(Instant::now())),
        })
    }
    async fn send(&self, r: RequestBuilder) -> Result<Response> {
        let mut gate = self.gate.lock().await;
        if *gate > Instant::now() {
            return Err(Error::Api(format!(
                "Rate limit: {}s",
                gate.duration_since(Instant::now()).as_secs() + 1
            )));
        }
        // NB: no per-request timeout on the builder — reqwest's `timeout` also
        // bounds streaming responses (NDJSON), which must stay open. The
        // connect_timeout(10s) from the client plus the overall send timeout
        // below cover stalls for these short non-streaming calls.
        let response = timeout(Duration::from_secs(20), r.bearer_auth(&*self.token).send())
            .await
            .map_err(|_| Error::Api("Request timed out".into()))??;
        let status = response.status();
        if status.as_u16() == 429 {
            // Respect server-provided delay verbatim (it may be < 60s);
            // fall back to 60s only when the header is absent/unparsable.
            let seconds = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                .unwrap_or(60)
                .min(86400);
            *gate = Instant::now() + Duration::from_secs(seconds);
            return Err(Error::Api(format!("429: wait {seconds}s")));
        }
        if !status.is_success() {
            // Read the error body *before* applying an outer timeout to it,
            // then cap the displayed length. Previously a slow body read or a
            // nested-timeout race silently dropped the whole error text.
            let text = match timeout(Duration::from_secs(5), response.text()).await {
                Ok(Ok(t)) => t,
                Ok(Err(e)) => format!("<body read failed: {e}>"),
                Err(_) => "<body read timed out>".to_string(),
            };
            let brief: String = text
                .chars()
                .filter(|c| !c.is_control())
                .take(180)
                .collect();
            return Err(Error::Api(if brief.is_empty() {
                format!("{status}")
            } else {
                format!("{status}: {brief}")
            }));
        }
        Ok(response)
    }
    pub async fn get_account(&self) -> Result<Account> {
        let data = self
            .send(
                // NB: no `.timeout()` here — reqwest's per-request timeout also
                // bounds the response body read and would break streaming.
                self.http.get(format!("{BASE}/account")),
            )
            .await?
            .bytes()
            .await?;
        Ok(serde_json::from_slice(&data)?)
    }
    pub fn stream_events(&self, tx: Tx) -> JoinHandle<()> {
        self.stream(None, tx)
    }
    pub fn stream_game(&self, id: String, tx: Tx) -> JoinHandle<()> {
        self.stream(Some(id), tx)
    }
    fn stream(&self, id: Option<String>, tx: Tx) -> JoinHandle<()> {
        let api = self.clone();
        tokio::spawn(async move {
            let mut delay = 2;
            loop {
                let start = Instant::now();
                let result = api.read(id.as_deref(), &tx).await;
                if tx.is_closed() {
                    break;
                }
                if id.is_none() {
                    let _ = tx.send(Msg::Online(false)).await;
                }
                if let Err(e) = result {
                    let _ = tx.send(Msg::Error(e.to_string())).await;
                }
                if start.elapsed().as_secs() > 30 {
                    delay = 2
                }
                sleep(Duration::from_secs(delay)).await;
                delay = (delay * 2).min(60);
            }
        })
    }
    async fn read(&self, id: Option<&str>, tx: &Tx) -> Result<()> {
        let path = id.map_or_else(
            || "stream/event".into(),
            |i| format!("board/game/stream/{i}"),
        );
        let res = self.send(self.http.get(format!("{BASE}/{path}"))).await?;
        if id.is_none() {
            let _ = tx.send(Msg::Online(true)).await;
        }
        let reader = StreamReader::new(res.bytes_stream().map_err(std::io::Error::other));
        let mut lines = FramedRead::new(reader, LinesCodec::new_with_max_length(1048576));
        while let Some(line) = timeout(Duration::from_secs(65), lines.next())
            .await
            .map_err(|_| Error::Api("Stream timeout".into()))?
        {
            let line = line.map_err(|e| Error::Api(e.to_string()))?;
            if line.trim().is_empty() {
                continue;
            }
            let msg = match id {
                Some(i) => Msg::Board(i.into(), serde_json::from_str(&line)?),
                None => Msg::Global(serde_json::from_str(&line)?),
            };
            if tx.send(msg).await.is_err() {
                break;
            }
        }
        Ok(())
    }
    pub async fn create_seek(
        &self,
        time_minutes: u16,
        increment_seconds: u16,
        rated: bool,
    ) -> Result<()> {
        let mut res = self
            .send(self.http.post(format!("{BASE}/board/seek")).form(&[
                ("time", time_minutes.to_string()),
                ("increment", increment_seconds.to_string()),
                ("rated", rated.to_string()),
            ]))
            .await?;
        while res.chunk().await?.is_some() {}
        Ok(())
    }
    async fn action(&self, id: &str, path: &str) -> Result<()> {
        self.send(self.http.post(format!("{BASE}/board/game/{id}/{path}")))
            .await?;
        Ok(())
    }
    pub async fn make_move(&self, id: &str, m: &str) -> Result<()> {
        self.action(id, &format!("move/{m}")).await
    }
    pub async fn resign_game(&self, id: &str) -> Result<()> {
        self.action(id, "resign").await
    }
    pub async fn abort_game(&self, id: &str) -> Result<()> {
        self.action(id, "abort").await
    }
    pub async fn offer_draw(&self, id: &str) -> Result<()> {
        self.action(id, "draw/yes").await
    }
}
