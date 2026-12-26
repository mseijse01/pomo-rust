//! The big-digit font, drawn two ways:
//! - proportional: each pixel is two cells wide, since terminal cells are
//!   about twice as tall as wide, so digits look square rather than tall
//! - compact: half-blocks pack two pixel rows into one text row, for small
//!   terminals

use ratatui::layout::Rect;

fn glyph(ch: char) -> [&'static str; 5] {
    match ch {
        '0' => ["###", "#.#", "#.#", "#.#", "###"],
        '1' => ["..#", "..#", "..#", "..#", "..#"],
        '2' => ["###", "..#", "###", "#..", "###"],
        '3' => ["###", "..#", "###", "..#", "###"],
        '4' => ["#.#", "#.#", "###", "..#", "..#"],
        '5' => ["###", "#..", "###", "..#", "###"],
        '6' => ["###", "#..", "###", "#.#", "###"],
        '7' => ["###", "..#", "..#", "..#", "..#"],
        '8' => ["###", "#.#", "###", "#.#", "###"],
        '9' => ["###", "#.#", "###", "..#", "###"],
        ':' => [".", "#", ".", "#", "."],
        _ => ["...", "...", "...", "...", "..."],
    }
}

/// Proportional digits: 5 rows, pixels two cells wide, one pixel between glyphs.
fn big_time(text: &str) -> Vec<String> {
    let mut rows = vec![String::new(); 5];
    for (i, ch) in text.chars().enumerate() {
        for (row, pixels) in rows.iter_mut().zip(glyph(ch)) {
            if i > 0 {
                row.push_str("  ");
            }
            for pixel in pixels.chars() {
                row.push_str(if pixel == '#' { "██" } else { "  " });
            }
        }
    }
    rows
}

/// Compact digits: 3 rows of half-blocks, one cell between glyphs.
fn compact_time(text: &str) -> Vec<String> {
    let mut rows = vec![String::new(); 3];
    for (i, ch) in text.chars().enumerate() {
        let g = glyph(ch);
        for (r, row) in rows.iter_mut().enumerate() {
            if i > 0 {
                row.push(' ');
            }
            let top = g[2 * r].as_bytes();
            let bottom = g.get(2 * r + 1).map(|b| b.as_bytes());
            for (c, &t) in top.iter().enumerate() {
                let b = bottom.is_some_and(|b| b[c] == b'#');
                row.push(match (t == b'#', b) {
                    (true, true) => '█',
                    (true, false) => '▀',
                    (false, true) => '▄',
                    (false, false) => ' ',
                });
            }
        }
    }
    rows
}

/// Proportional digits if they fit in `area` with some margin, else compact.
pub(super) fn time_rows(text: &str, area: Rect) -> Vec<String> {
    let big = big_time(text);
    let width = big[0].chars().count() as u16;
    // Block around the digits: title, task, gap, 5 digit rows, gap, status
    if width + 4 <= area.width && area.height >= 10 {
        big
    } else {
        compact_time(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_match_the_chosen_styles() {
        assert_eq!(
            big_time("25:00"),
            [
                "██████  ██████      ██████  ██████",
                "    ██  ██      ██  ██  ██  ██  ██",
                "██████  ██████      ██  ██  ██  ██",
                "██          ██  ██  ██  ██  ██  ██",
                "██████  ██████      ██████  ██████",
            ]
        );
        assert_eq!(
            compact_time("25:00"),
            [
                "▀▀█ █▀▀ ▄ █▀█ █▀█",
                "█▀▀ ▀▀█ ▄ █ █ █ █",
                "▀▀▀ ▀▀▀   ▀▀▀ ▀▀▀"
            ]
        );
    }
}
