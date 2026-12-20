use crate::{
    api::{Player, State},
    error::{Error, Result},
};
use shakmaty::{
    fen::Fen, san::SanPlus, uci::UciMove, CastlingMode, Chess, Color, Piece, Position, Role, Square,
};
use std::time::Instant;
pub struct Game {
    pub id: String,
    pub me: Color,
    pub players: [Player; 2],
    pub initial: Chess,
    pub pos: Chess,
    pub history: Vec<(String, String)>,
    pub taken: [String; 2],
    pub last: Option<(Square, Square)>,
    pub selected: Option<Square>,
    pub legal: Vec<Square>,
    pub time: [u64; 2],
    pub status: String,
    pub winner: Option<String>,
    pub draw: bool,
    pub scroll: usize,
    clock: Instant,
}
pub fn idx(c: Color) -> usize {
    usize::from(c == Color::Black)
}
pub fn symbol(p: Piece) -> char {
    let n = match p.role {
        Role::King => 0,
        Role::Queen => 1,
        Role::Rook => 2,
        Role::Bishop => 3,
        Role::Knight => 4,
        Role::Pawn => 5,
    };
    char::from_u32(0x2654 + n + 6 * idx(p.color) as u32).unwrap_or('?')
}
impl Game {
    pub fn new(id: String, me: Color) -> Self {
        Self {
            id,
            me,
            players: Default::default(),
            initial: Chess::default(),
            pos: Chess::default(),
            history: vec![],
            taken: Default::default(),
            last: None,
            selected: None,
            legal: vec![],
            time: [0, 0],
            status: "loading".into(),
            winner: None,
            draw: false,
            scroll: 0,
            clock: Instant::now(),
        }
    }
    pub fn active(&self) -> bool {
        self.status == "started"
    }
    pub fn ended(&self) -> bool {
        !self.active() && self.status != "loading" && self.status != "created"
    }
    pub fn setup(&mut self, fen: &str) -> Result<()> {
        self.initial = if fen == "startpos" {
            Chess::default()
        } else {
            fen.parse::<Fen>()
                .map_err(|e| Error::Api(e.to_string()))?
                .into_position(CastlingMode::Standard)
                .map_err(|e| Error::Api(e.to_string()))?
        };
        Ok(())
    }
    pub fn sync(&mut self, s: State) -> Result<()> {
        let mut pos = self.initial.clone();
        let mut history = vec![];
        let mut last = None;
        let mut taken = [String::new(), String::new()];
        for raw in s.moves.split_whitespace() {
            let bad = || Error::Move(raw.into());
            let u = raw.parse::<UciMove>().map_err(|_| bad())?;
            let m = u.to_move(&pos).map_err(|_| bad())?;
            if let UciMove::Normal { from, to, .. } = UciMove::from_standard(&m) {
                last = Some((from, to))
            }
            if let Some(role) = m.capture() {
                taken[idx(pos.turn())].push(symbol(Piece {
                    role,
                    color: !pos.turn(),
                }))
            }
            let san = SanPlus::from_move_and_play_unchecked(&mut pos, &m);
            history.push((raw.into(), san.to_string()))
        }
        if history != self.history {
            self.clear();
            self.scroll = 0
        }
        self.history = history;
        self.pos = pos;
        self.taken = taken;
        self.last = last;
        self.time = [s.wtime, s.btime];
        self.status = s.status;
        self.winner = s.winner;
        self.clock = Instant::now();
        self.draw = if self.me == Color::White {
            s.bdraw
        } else {
            s.wdraw
        }
        .unwrap_or(false);
        Ok(())
    }
    pub fn tick(&mut self) {
        let now = Instant::now();
        if self.active() && self.history.len() >= 2 {
            let t = &mut self.time[idx(self.pos.turn())];
            *t = t.saturating_sub(now.duration_since(self.clock).as_millis() as u64);
        }
        self.clock = now;
    }
    pub fn clear(&mut self) {
        self.selected = None;
        self.legal.clear()
    }
    pub fn validate(&self, text: &str) -> Result<String> {
        if !self.active() || self.pos.turn() != self.me {
            return Err(Error::Move("Not your turn".into()));
        }
        let short = if self.me == Color::White {
            "e1g1"
        } else {
            "e8g8"
        };
        let long = if self.me == Color::White {
            "e1c1"
        } else {
            "e8c8"
        };
        let lower = text.to_ascii_lowercase().replace('0', "o");
        let raw = match lower.as_str() {
            "o-o" => short,
            "o-o-o" => long,
            s => s,
        };
        let bad = || Error::Move(text.into());
        let m = raw
            .parse::<UciMove>()
            .map_err(|_| bad())?
            .to_move(&self.pos)
            .map_err(|_| bad())?;
        Ok(UciMove::from_standard(&m).to_string())
    }
    pub fn click(&mut self, sq: Square) -> Option<String> {
        if !self.active() || self.pos.turn() != self.me {
            return None;
        }
        if let Some(from) = self.selected {
            if self.legal.contains(&sq) {
                let mut raw = format!("{from}{sq}");
                if self.pos.board().role_at(from) == Some(Role::Pawn)
                    && matches!(sq.rank().char(), '1' | '8')
                {
                    raw.push('q')
                }
                self.clear();
                return Some(raw);
            }
        }
        let same = self.selected == Some(sq);
        self.clear();
        if !same && self.pos.board().color_at(sq) == Some(self.me) {
            self.selected = Some(sq);
            for m in self.pos.legal_moves() {
                if let UciMove::Normal { from, to, .. } = UciMove::from_standard(&m) {
                    if from == sq {
                        self.legal.push(to)
                    }
                }
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moves() -> Result<()> {
        let mut g = Game::new(String::new(), Color::White);
        g.status = "started".into();
        assert!(g.validate("e2e5").is_err());
        g.click(Square::E2);
        assert_eq!(g.click(Square::E4).as_deref(), Some("e2e4"));
        g.sync(serde_json::from_str(r#"{"moves":"e2e4 e7e5 g1f3 b8c6 f1c4 f8c5","wtime":10000,"btime":20000,"status":"started"}"#)?)?;
        assert_eq!(g.validate("O-O")?, "e1g1");
        assert_eq!(g.history[2].1, "Nf3");
        Ok(())
    }
}
