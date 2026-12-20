//! Solid Unicode glyphs with high-contrast styling for both sides.
use ratatui::style::Color;
use shakmaty::{Color as Side, Piece};

/// Filled glyphs for both colors (outline ♔/♕ are too thin for terminals).
pub fn glyph(p: Piece) -> char {
    let n = match p.role {
        shakmaty::Role::King => 0,
        shakmaty::Role::Queen => 1,
        shakmaty::Role::Rook => 2,
        shakmaty::Role::Bishop => 3,
        shakmaty::Role::Knight => 4,
        shakmaty::Role::Pawn => 5,
    };
    char::from_u32(0x265A + n).unwrap_or('?') // filled set ♚♛♜♝♞♟ (U+265A..U+265F)
}

/// Ivory-white pieces, bolded to pop on light and dark squares alike.
pub const WHITE: Color = Color::Rgb(248, 248, 242);
/// Near-black pieces; the bold weight keeps them readable even on the dark
/// square background.
pub const BLACK: Color = Color::Rgb(20, 20, 25);

pub fn fg(side: Side) -> Color {
    match side {
        Side::White => WHITE,
        _ => BLACK,
    }
}

/// Cell width tiers (chars): big / medium / compact fallback.
pub const W_BIG: u16 = 7;
pub const W_MED: u16 = 5;
pub const W_SMALL: u16 = 3;
/// Cell height in rows: 3 normally, 1 when the terminal is very short.
pub const H_BIG: u16 = 3;
pub const H_SMALL: u16 = 1;

/// Pick the largest cell size that fits the given board area (excluding the
/// coordinate gutter: 2 cols left, 1 row bottom).
pub fn cell_size(avail_w: u16, avail_h: u16) -> (u16, u16) {
    let h = if avail_h >= H_BIG * 8 { H_BIG } else { H_SMALL };
    let w = if avail_w >= W_BIG * 8 {
        W_BIG
    } else if avail_w >= W_MED * 8 {
        W_MED
    } else {
        W_SMALL.max(1)
    };
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tiers() {
        assert_eq!(cell_size(64, 24), (W_BIG, H_BIG));
        assert_eq!(cell_size(44, 24), (W_MED, H_BIG));
        assert_eq!(cell_size(64, 12), (W_BIG, H_SMALL));
        assert_eq!(cell_size(20, 8), (W_SMALL, H_SMALL));
    }
    #[test]
    fn solid_glyphs() {
        let p = Piece {
            color: Side::Black,
            role: shakmaty::Role::King,
        };
        assert_eq!(glyph(p), '♚');
        let p = Piece {
            color: Side::White,
            role: shakmaty::Role::Pawn,
        };
        assert_eq!(glyph(p), '♟');
    }
}
