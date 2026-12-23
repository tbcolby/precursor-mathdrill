//! Big digits for the problem on screen, built from rectangles: the largest
//! system font is 30 pixels high, and a sum wants to be read at arm's length.

/// Glyph cell: 5 wide, 7 high, one column between.
pub const W: i32 = 5;
pub const H: i32 = 7;

/// Rows top to bottom, the leftmost pixel in bit 4. Unknown characters are blank.
fn glyph(c: char) -> [u8; 7] {
    match c {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        'x' => [0, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0],
        // the division sign, not a slash
        '/' => [0, 0b00100, 0, 0b11111, 0, 0b00100, 0],
        '=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        '?' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0, 0b00100],
        ':' => [0, 0b00100, 0, 0, 0, 0b00100, 0],
        '_' => [0, 0, 0, 0, 0, 0, 0b11111],
        _ => [0; 7],
    }
}

/// A space is narrower than a digit.
fn advance(c: char) -> i32 { if c == ' ' { 3 } else { W + 1 } }

/// Width in cells, without the last gap.
pub fn cells(text: &str) -> i32 { (text.chars().map(advance).sum::<i32>() - 1).max(0) }

/// The largest scale (pixels per cell, at least 1) that fits.
pub fn fit(text: &str, max_w: i32, max_h: i32) -> i32 { (max_w / cells(text).max(1)).min(max_h / H).max(1) }

/// Inclusive rectangles `(x0, y0, x1, y1)` from the top left of the text, one
/// for each run of pixels in a row.
pub fn rects(text: &str, scale: i32) -> Vec<(i32, i32, i32, i32)> {
    let mut out = Vec::new();
    let mut x = 0;
    for c in text.chars() {
        for (row, bits) in glyph(c).iter().enumerate() {
            let on = |col: i32| (0..W).contains(&col) && bits & (1 << (W - 1 - col)) != 0;
            let mut col = 0;
            while col < W {
                let from = col;
                while on(col) {
                    col += 1;
                }
                if col > from {
                    let y = row as i32 * scale;
                    out.push(((x + from) * scale, y, (x + col) * scale - 1, y + scale - 1));
                }
                col += 1;
            }
        }
        x += advance(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_character_of_a_problem_has_a_shape_and_no_two_match() {
        let all: Vec<char> = "0123456789+-x/=?_:".chars().collect();
        for (i, &a) in all.iter().enumerate() {
            assert_ne!(glyph(a), [0; 7], "{a}");
            for &b in &all[i + 1..] {
                assert_ne!(glyph(a), glyph(b), "{a} {b}");
            }
        }
    }

    #[test]
    fn the_longest_problem_fits_the_screen_at_a_readable_size() {
        for t in ["2401 / 49", "49 x 49", "-999999_", "2401 / 49 = 49"] {
            let s = fit(t, 320, 70);
            assert!(s >= 4, "{t}: {s}");
            for (x0, y0, x1, y1) in rects(t, s) {
                assert!(x0 >= 0 && y0 >= 0 && x0 <= x1 && y0 <= y1 && x1 < 320 && y1 < 70, "{t}");
            }
        }
        assert_eq!(fit("", 320, 70), 10);
    }

    #[test]
    fn runs_cover_the_glyph_exactly() {
        for c in "0123456789".chars() {
            let on: u32 = glyph(c).iter().map(|r| r.count_ones()).sum();
            let area: i32 = rects(&c.to_string(), 3).iter().map(|r| (r.2 - r.0 + 1) * (r.3 - r.1 + 1)).sum();
            assert_eq!(area, on as i32 * 9, "{c}");
        }
    }
}
