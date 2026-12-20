use super::{board, pieces, Grid};
use crate::state::*;
use ratatui::{
    layout::{Constraint::*, Layout, Rect},
    style::{Color, Stylize},
    text::Line,
    widgets::{Block, Clear, Paragraph, Wrap},
    Frame,
};
use shakmaty::Position;
const MINT: Color = Color::Rgb(94, 227, 179);
fn panel(title: &str) -> Block<'_> {
    Block::bordered()
        .border_style(Color::DarkGray)
        .title(title.fg(MINT))
}
fn logs(f: &mut Frame, r: Rect, a: &App) {
    let mut lines = a
        .log
        .iter()
        .rev()
        .take(r.height.saturating_sub(2) as usize)
        .map(|s| Line::from(s.as_str()))
        .collect::<Vec<_>>();
    lines.reverse();
    f.render_widget(Paragraph::new(lines).block(panel(" Events ")), r)
}
fn clock(ms: u64) -> String {
    if ms < 10000 {
        format!("{}.{:01}", ms / 1000, ms % 1000 / 100)
    } else {
        format!("{:02}:{:02}", ms / 60000, ms / 1000 % 60)
    }
}
pub fn render(f: &mut Frame, a: &mut App) {
    let r = f.area();
    a.grid = Grid::default();
    // Board needs at least the compact tier: 8*3 cols + gutter, 8 rows + gutter.
    if r.width < 68 || r.height < 23 {
        f.render_widget(Paragraph::new("Minimum 68 × 23 · Ctrl+C exit"), r);
        return;
    }
    // Reserve enough body height so the board area can host the big 7x3 cells
    // (8*3 rows + 1 row file-label gutter); Min() keeps panels from collapsing
    // when the terminal is squeezed to its minimum size.
    let [header, body, keys, err] =
        Layout::vertical([Length(2), Min(25), Length(1), Length(1)]).areas(r);
    let user = a
        .profile
        .as_ref()
        .map(|p| {
            format!(
                "{} {}",
                p.username,
                p.perfs
                    .get("rapid")
                    .map(|v| format!("({})", v.rating))
                    .unwrap_or_default()
            )
        })
        .unwrap_or_default();
    f.render_widget(
        Paragraph::new(Line::from(vec![
            " ♞ Lichess TUI    ".bold().fg(MINT),
            user.into(),
            if a.online {
                "   ● Online".green()
            } else {
                "   ○ Offline".yellow()
            },
        ])),
        header,
    );
    let hint = match a.screen {
        Screen::Lobby => " ↑↓ Control   r Rated/Casual   Enter Search   q Quit",
        Screen::Searching => " Esc Cancel",
        Screen::InGame if a.game.ended() => " Esc Lobby   ↑↓ History",
        Screen::InGame => " Enter Move  Ctrl+X Abort/Resign  Ctrl+D Draw  ↑↓ History",
    };
    f.render_widget(Paragraph::new(hint).fg(MINT), keys);
    f.render_widget(Paragraph::new(a.error.as_str()).red(), err);
    if a.screen != Screen::InGame {
        let [menu, right] = Layout::horizontal([Length(26), Min(0)]).areas(body);
        let lines = TIMES
            .iter()
            .enumerate()
            .map(|(i, (t, b))| {
                let s = format!(
                    "  {t:>2} + {b:<2}  {}",
                    if *t >= 30 { "Classical" } else { "Rapid" }
                );
                if i == a.choice {
                    Line::from(s.bg(MINT).black())
                } else {
                    Line::from(s)
                }
            })
            .collect::<Vec<_>>();
        f.render_widget(
            Paragraph::new(lines).block(panel(if a.rated { " Rated " } else { " Casual " })),
            menu,
        );
        if a.api.is_none() {
            let [help, log] = Layout::vertical([Length(9), Min(0)]).areas(right);
            f.render_widget(Paragraph::new("Create a board:play token at https://lichess.org/account/oauth/token/create\nSet LICHESS_TOKEN in your environment and restart lichess-tui.").wrap(Wrap{trim:true}).block(panel(" Authentication ")),help);
            logs(f, log, a)
        } else {
            logs(f, right, a)
        }
        if a.screen == Screen::Searching {
            let popup = Rect::new(r.x + r.width / 2 - 18, r.y + r.height / 2 - 3, 36, 6);
            f.render_widget(Clear, popup);
            let spin = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'][a.frame % 10];
            f.render_widget(
                Paragraph::new(format!("\n{spin} Searching for opponent...\nEsc to cancel"))
                    .centered()
                    .block(panel(" Matchmaking ")),
                popup,
            )
        }
        return;
    }
    let [left, right] = Layout::horizontal([Percentage(53), Percentage(47)]).areas(body);
    let g = &a.game;
    // Adaptive split: guarantee the board area can host at least the compact
    // 3x1 tier (8*3 + gutter cols / 8 + gutter rows) when the window is small.
    let board_w = ((8 * pieces::W_SMALL + 3) as u16).min(r.width.saturating_sub(30));
    let big_w = (8 * pieces::W_BIG + 2) as u16;
    let left = if body.width >= big_w {
        left
    } else {
        Rect::new(left.x, left.y, board_w.max(left.width), left.height)
    };
    a.grid = board(f, left, g);
    let [top, bottom, hist, input, log] =
        Layout::vertical([Length(3), Length(3), Min(4), Length(3), Length(5)]).areas(right);
    for (area, c) in [(top, !g.me), (bottom, g.me)] {
        let i = idx(c);
        let p = &g.players[i];
        let name = p.name.as_deref().unwrap_or("Player");
        let rating = p.rating.map(|r| r.to_string()).unwrap_or_default();
        let title = format!(" {c} · {name} {rating} ");
        let active = g.active() && g.pos.turn() == c;
        f.render_widget(
            Paragraph::new(format!(" {}  {}", clock(g.time[i]), g.taken[i]))
                .block(panel(&title))
                .fg(if active { MINT } else { Color::White }),
            area,
        )
    }
    let moves = g
        .history
        .chunks(2)
        .enumerate()
        .rev()
        .skip(g.scroll)
        .take(hist.height.saturating_sub(2) as usize)
        .map(|(i, p)| {
            Line::from(format!(
                " {:>3}. {:<10} {}",
                i + 1,
                p[0].1,
                p.get(1).map_or("", |v| v.1.as_str())
            ))
        })
        .collect::<Vec<_>>();
    f.render_widget(
        Paragraph::new(moves.into_iter().rev().collect::<Vec<_>>()).block(panel(" Moves ")),
        hist,
    );
    let msg = if g.ended() {
        format!("{} · {}", g.status, g.winner.as_deref().unwrap_or("—"))
    } else {
        format!("> {}_", a.input)
    };
    f.render_widget(
        Paragraph::new(msg).block(panel(if g.draw {
            " Draw? Ctrl+D "
        } else {
            " UCI / O-O "
        })),
        input,
    );
    logs(f, log, a)
}
