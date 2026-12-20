use super::Game;
use crate::{
    api::*,
    error::Result,
    event::{Msg, Tx},
    ui::Grid,
};
use crossterm::event::{
    Event, KeyCode as K, KeyEventKind, KeyModifiers as Mods, MouseButton, MouseEventKind as Mouse,
};
use shakmaty::Color;
use std::collections::VecDeque;
use tokio::task::JoinHandle;
pub const TIMES: [(u16, u16); 5] = [(10, 0), (10, 5), (15, 10), (20, 0), (30, 0)];
#[derive(PartialEq)]
pub enum Screen {
    Lobby,
    Searching,
    InGame,
}
enum Action {
    Move(String),
    Draw,
    Abort,
    Resign,
}
pub struct App {
    pub screen: Screen,
    pub api: Option<Api>,
    pub profile: Option<Account>,
    pub online: bool,
    pub choice: usize,
    pub rated: bool,
    pub log: VecDeque<String>,
    pub error: String,
    pub input: String,
    pub game: Game,
    pub grid: Grid,
    pub frame: usize,
    tx: Tx,
    seek: Option<JoinHandle<()>>,
    stream: Option<JoinHandle<()>>,
    seq: u64,
    busy: bool,
}
impl App {
    pub fn new(tx: Tx) -> Result<Self> {
        let api = std::env::var("LICHESS_TOKEN")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| Api::new(v.trim().into()))
            .transpose()?;
        let mut app = Self {
            api,
            tx,
            screen: Screen::Lobby,
            profile: None,
            online: false,
            choice: 0,
            rated: false,
            log: VecDeque::new(),
            error: String::new(),
            input: String::new(),
            game: Game::new(String::new(), Color::White),
            grid: Grid::default(),
            frame: 0,
            seq: 0,
            seek: None,
            stream: None,
            busy: false,
        };
        if let Some(api) = app.api.clone() {
            app.note("Connecting...");
            let out = app.tx.clone();
            api.stream_events(app.tx.clone());
            tokio::spawn(async move {
                let _ = out.send(Msg::Account(api.get_account().await)).await;
            });
        } else {
            app.note("LICHESS_TOKEN not set")
        };
        Ok(app)
    }
    fn note(&mut self, s: impl Into<String>) {
        if self.log.len() >= 100 {
            self.log.pop_front();
        }
        self.log.push_back(
            s.into()
                .chars()
                .filter(|c| !c.is_control())
                .take(300)
                .collect(),
        );
    }
    fn fail(&mut self, e: impl ToString) {
        self.error = e.to_string();
        self.note(self.error.clone())
    }
    fn cancel(&mut self) {
        self.seq += 1;
        if let Some(j) = self.seek.take() {
            j.abort()
        }
        self.screen = Screen::Lobby;
    }
    fn search(&mut self) {
        // Cancel any previous pending seek before starting a new one, so stale
        // responses can't leak connections or resurrect an old UI state.
        if let Some(j) = self.seek.take() {
            j.abort()
        }
        if !self.online {
            self.fail("Not connected. Check LICHESS_TOKEN (board:play)");
            return;
        }
        if let Some(api) = self.api.clone() {
            let tx = self.tx.clone();
            self.screen = Screen::Searching;
            let rated = self.rated;
            let (t, i) = TIMES[self.choice];
            self.seq += 1;
            let seq = self.seq;
            self.note(format!("Seeking {t}+{i}"));
            self.seek = Some(tokio::spawn(async move {
                let result = api.create_seek(t, i, rated).await;
                let _ = tx.send(Msg::Seek(seq, result)).await;
            }))
        }
    }
    fn action(&mut self, a: Action) {
        if self.busy || !self.game.active() {
            return;
        }
        if let Some(api) = self.api.clone() {
            let tx = self.tx.clone();
            let id = self.game.id.clone();
            self.busy = true;
            tokio::spawn(async move {
                let r = match a {
                    Action::Move(m) => api.make_move(&id, &m).await,
                    Action::Draw => api.offer_draw(&id).await,
                    Action::Abort => api.abort_game(&id).await,
                    Action::Resign => api.resign_game(&id).await,
                };
                let _ = tx.send(Msg::Action(id, r)).await;
            });
        }
    }
    fn submit(&mut self) {
        match self.game.validate(&self.input) {
            Ok(m) => {
                self.input.clear();
                self.game.clear();
                self.action(Action::Move(m))
            }
            Err(e) => self.fail(e),
        }
    }
    fn global(&mut self, e: EventStream) {
        match e {
            EventStream::Challenge { challenge } => {
                self.note(format!("Challenge: lichess.org/{}", challenge.id))
            }
            EventStream::GameStart { game } => {
                if game
                    .variant
                    .is_some_and(|v| v.key != "standard" && v.key != "fromPosition")
                {
                    self.note("Unsupported variant");
                    return;
                }
                if self.screen == Screen::InGame && !self.game.ended() {
                    return;
                }
                if let Some(api) = self.api.clone() {
                    // A new game is starting: cancel the pending seek task and
                    // drop its connection instead of letting it hang until the
                    // 20s request timeout.
                    self.cancel();
                    if let Some(j) = self.stream.take() {
                        j.abort()
                    }
                    self.screen = Screen::InGame;
                    self.busy = false;
                    self.input.clear();
                    self.error.clear();
                    self.note(format!("Game {}", game.id));
                    self.game = Game::new(
                        game.id.clone(),
                        if game.color == "black" {
                            Color::Black
                        } else {
                            Color::White
                        },
                    );
                    self.stream = Some(api.stream_game(game.id, self.tx.clone()))
                }
            }
            EventStream::GameFinish { game } if game.id == self.game.id && !self.game.ended() => {
                self.game.status = "finished".into();
                self.game.winner = game.winner;
                self.note("Game finished")
            }
            _ => {}
        }
    }
    fn board(&mut self, e: GameStream) -> Result<()> {
        let s = match e {
            GameStream::GameFull {
                white,
                black,
                initial_fen,
                state,
            } => {
                self.game.setup(&initial_fen)?;
                self.game.players = [white, black];
                state
            }
            GameStream::GameState(s) => s,
            GameStream::ChatLine { username, text } => {
                self.note(format!("{username}: {text}"));
                return Ok(());
            }
            _ => return Ok(()),
        };
        let draw = self.game.draw;
        self.game.sync(s)?;
        if self.game.draw && !draw {
            self.note("Draw offered: Ctrl+D to accept")
        }
        if self.game.ended() {
            if let Some(j) = self.stream.take() {
                j.abort()
            }
            self.note(format!(
                "{} · {}",
                self.game.status,
                self.game.winner.as_deref().unwrap_or("no winner")
            ))
        }
        Ok(())
    }
    fn scroll(&mut self, up: bool) {
        let g = &mut self.game;
        g.scroll = if up {
            (g.scroll + 1).min(g.history.len().div_ceil(2).saturating_sub(1))
        } else {
            g.scroll.saturating_sub(1)
        }
    }
    fn input(&mut self, e: Event) -> bool {
        match e {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                self.error.clear();
                let ctrl = k.modifiers.contains(Mods::CONTROL);
                if ctrl && k.code == K::Char('c') {
                    return true;
                }
                match self.screen {
                    Screen::Lobby => match k.code {
                        K::Char('q') => return true,
                        K::Down => self.choice = (self.choice + 1) % TIMES.len(),
                        K::Up => self.choice = (self.choice + TIMES.len() - 1) % TIMES.len(),
                        K::Char('r') => self.rated = !self.rated,
                        K::Enter => self.search(),
                        _ => {}
                    },
                    Screen::Searching => {
                        if k.code == K::Esc {
                            self.cancel();
                            self.note("Search cancelled")
                        }
                    }
                    Screen::InGame => match k.code {
                        K::Esc if self.game.ended() => {
                            if let Some(j) = self.stream.take() {
                                j.abort()
                            }
                            self.screen = Screen::Lobby
                        }
                        K::Esc => {
                            self.input.clear();
                            self.game.clear()
                        }
                        K::Char('x') if ctrl => self.action(if self.game.history.len() < 2 {
                            Action::Abort
                        } else {
                            Action::Resign
                        }),
                        K::Char('d') if ctrl => self.action(Action::Draw),
                        K::Up => self.scroll(true),
                        K::Down => self.scroll(false),
                        K::Enter => self.submit(),
                        K::Backspace => {
                            self.input.pop();
                        }
                        K::Char(c) if !ctrl && self.input.len() < 5 && c.is_ascii_graphic() => {
                            self.input.push(c)
                        }
                        _ => {}
                    },
                }
            }
            Event::Mouse(m) if self.screen == Screen::InGame => match m.kind {
                Mouse::Down(MouseButton::Left) => {
                    if let Some(sq) = self.grid.hit(m.column, m.row, self.game.me) {
                        self.error.clear();
                        if let Some(raw) = self.game.click(sq) {
                            self.input = raw;
                            self.submit()
                        }
                    }
                }
                Mouse::ScrollUp => self.scroll(true),
                Mouse::ScrollDown => self.scroll(false),
                _ => {}
            },
            _ => {}
        }
        false
    }
    pub fn handle(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Quit => return true,
            Msg::Input(e) => return self.input(e),
            Msg::Tick => {
                self.frame = self.frame.wrapping_add(1);
                self.game.tick()
            }
            Msg::Online(b) => {
                self.online = b;
                if b {
                    self.error.clear();
                    self.note("Connected to Lichess")
                } else {
                    self.note("Reconnecting...")
                }
            }
            Msg::Account(r) => match r {
                Ok(p) => self.profile = Some(p),
                Err(e) => self.fail(e),
            },
            Msg::Error(s) => self.fail(s),
            Msg::Global(e) => self.global(e),
            Msg::Board(id, e) if self.game.id == id && self.screen == Screen::InGame => {
                if let Err(e) = self.board(e) {
                    self.fail(e)
                }
            }
            Msg::Seek(n, r) if n == self.seq => {
                self.cancel();
                match r {
                    Err(e) => self.fail(e),
                    Ok(()) => self.note("Seek closed"),
                }
            }
            Msg::Action(id, r) if id == self.game.id => {
                self.busy = false;
                match r {
                    Ok(()) => self.note("Sent"),
                    Err(e) => self.fail(e),
                }
            }
            _ => {}
        }
        false
    }
}
