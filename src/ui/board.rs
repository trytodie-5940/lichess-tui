use crate::state::{symbol, Game};
use ratatui::{
    layout::Rect,
    style::{Color as C, Style, Stylize},
    widgets::{Block, Paragraph},
    Frame,
};
use shakmaty::{Color, Position, Square};
#[derive(Default)]
pub struct Grid {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
}
impl Grid {
    pub fn hit(&self, x: u16, y: u16, me: Color) -> Option<Square> {
        let file = x.checked_sub(self.x)?.checked_div(self.w)?;
        let row = y.checked_sub(self.y)?.checked_div(self.h)?;
        if file >= 8 || row >= 8 {
            return None;
        }
        let s = Square::new(u32::from((7 - row) * 8 + file));
        Some(if me == Color::White {
            s
        } else {
            s.rotate_180()
        })
    }
}
pub fn board(f: &mut Frame, r: Rect, g: &Game) -> Grid {
    let h = ((r.height - 1) / 8).min((r.width - 2) / 16).clamp(1, 5);
    let w = (h * 2).max(3);
    let grid = Grid {
        x: r.x + 2 + (r.width - 2 - w * 8) / 2,
        y: r.y + (r.height - 1 - h * 8) / 2,
        w,
        h,
    };
    for row in 0..8 {
        for col in 0..8 {
            let x = grid.x + w * col;
            let y = grid.y + h * row;
            let Some(s) = grid.hit(x, y, g.me) else {
                continue;
            };
            let bg = if g.selected == Some(s) {
                C::Yellow
            } else if g.legal.contains(&s) {
                C::LightCyan
            } else if g.last.is_some_and(|(a, b)| s == a || s == b) {
                C::Rgb(181, 184, 83)
            } else if s.is_light() {
                C::Rgb(203, 217, 199)
            } else {
                C::Rgb(101, 140, 126)
            };
            f.render_widget(Block::default().bg(bg), Rect::new(x, y, w, h));
            let p = g.pos.board().piece_at(s);
            let glyph = p
                .map(symbol)
                .unwrap_or(if g.legal.contains(&s) { '•' } else { ' ' });
            f.render_widget(
                Paragraph::new(glyph.to_string())
                    .style(Style::default().fg(C::Black).bold())
                    .centered(),
                Rect::new(x, y + h / 2, w, 1),
            );
            if col == 0 {
                f.render_widget(
                    Paragraph::new(s.rank().char().to_string()),
                    Rect::new(x - 2, y + h / 2, 1, 1),
                )
            }
            if row == 7 {
                f.render_widget(
                    Paragraph::new(s.file().char().to_string()).centered(),
                    Rect::new(x, y + h, w, 1),
                )
            }
        }
    }
    grid
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flip() {
        let g = Grid {
            x: 2,
            y: 1,
            w: 4,
            h: 2,
        };
        assert_eq!(g.hit(2, 1, Color::White), Some(Square::A8));
        assert_eq!(g.hit(2, 1, Color::Black), Some(Square::H1));
        assert_eq!(g.hit(34, 1, Color::Black), None)
    }
}
