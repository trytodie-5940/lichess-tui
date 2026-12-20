use crate::{
    api::{Account, EventStream, GameStream},
    error::Result,
};
use crossterm::event::{Event, EventStream as Input};
use futures_util::StreamExt;
use tokio::{
    sync::mpsc::Sender,
    time::{interval, Duration, MissedTickBehavior},
};
pub type Tx = Sender<Msg>;
pub enum Msg {
    Input(Event),
    Tick,
    Quit,
    Account(Result<Account>),
    Online(bool),
    Global(EventStream),
    Board(String, GameStream),
    Error(String),
    Seek(u64, Result<()>),
    Action(String, Result<()>),
}
pub fn start(tx: Tx) {
    tokio::spawn(async move {
        let mut input = Input::new();
        let mut ticks = interval(Duration::from_millis(100));
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        #[cfg(unix)]
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        loop {
            let msg = tokio::select! {
            item=input.next()=>match item {Some(Ok(e))=>Msg::Input(e),_=>Msg::Quit},
            _=ticks.tick()=>Msg::Tick,
            _=tokio::signal::ctrl_c()=>Msg::Quit,
            _=async {#[cfg(unix)] if let Some(s)=term.as_mut(){s.recv().await;return;} std::future::pending::<()>().await}=>Msg::Quit,
            };
            if tx.send(msg).await.is_err() {
                break;
            }
        }
    });
}
