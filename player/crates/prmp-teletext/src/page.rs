//! Pages as shown: 25 rows of 40 cells (EN 300 706 level 1.5: the
//! national characters, block mosaics, colours, double height, flash and
//! conceal), from the rows as sent.

use serde::Serialize;

/// Columns and rows of a page (row 0: the header, 24: the Fastext row).
pub const COLUMNS: usize = 40;
pub const ROWS: usize = 25;

/// Cell flags.
pub const DOUBLE: u8 = 1;
/// The lower half of a double-height row above: nothing of its own.
pub const BELOW: u8 = 2;
pub const FLASH: u8 = 4;
pub const CONCEAL: u8 = 8;

/// Block mosaics are characters of the Private Use Area: U+E200 plus the
/// six cells (bit 0 top left, 1 top right, 2 middle left, 3 middle right,
/// 4 bottom left, 5 bottom right), U+E240 plus them for separated ones.
pub const MOSAIC: u32 = 0xe200;
pub const SEPARATED: u32 = 0xe240;

/// One character cell: colours 0–7 (black, red, green, yellow, blue,
/// magenta, cyan, white).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: u8,
    pub bg: u8,
    pub flags: u8,
}

impl Default for Cell {
    fn default() -> Self {
        Cell { ch: ' ', fg: 7, bg: 0, flags: 0 }
    }
}

pub type Row = [Cell; COLUMNS];

/// The positions of the national characters in G0 Latin.
const NATIONAL_AT: [u8; 13] = [0x23, 0x24, 0x40, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x7b, 0x7c, 0x7d, 0x7e];

/// The national option subsets (EN 300 706 table 36), by table 32's
/// number.
const NATIONAL: [[char; 13]; 7] = [
    ['£', '$', '@', '←', '½', '→', '↑', '#', '―', '¼', '‖', '¾', '÷'],
    ['#', '$', '§', 'Ä', 'Ö', 'Ü', '^', '_', '°', 'ä', 'ö', 'ü', 'ß'],
    ['#', '¤', 'É', 'Ä', 'Ö', 'Å', 'Ü', '_', 'é', 'ä', 'ö', 'å', 'ü'],
    ['£', '$', 'é', '°', 'ç', '→', '↑', '#', 'ù', 'à', 'ò', 'è', 'ì'],
    ['é', 'ï', 'à', 'ë', 'ê', 'ù', 'î', '#', 'è', 'â', 'ô', 'û', 'ç'],
    ['ç', '$', '¡', 'á', 'é', 'í', 'ó', 'ú', '¿', 'ü', 'ñ', 'è', 'à'],
    ['#', 'ů', 'č', 'ť', 'ž', 'ý', 'í', 'ř', 'é', 'á', 'ě', 'ú', 'š'],
];

/// A G0 Latin character (0x20–0x7F) in a national option subset.
pub fn g0(c: u8, national: u8) -> char {
    if let Some(i) = NATIONAL_AT.iter().position(|&p| p == c) {
        return NATIONAL[usize::from(national.min(6))][i];
    }
    match c {
        0x7f => '■',
        0x20..=0x7e => char::from(c),
        _ => ' ',
    }
}

/// The mosaic character of a G1 code (0x20–0x3F, 0x60–0x7F).
pub fn mosaic(c: u8, separated: bool) -> char {
    let cells = u32::from((c & 0x1f) | ((c & 0x40) >> 1));
    char::from_u32(if separated { SEPARATED } else { MOSAIC } + cells).unwrap_or(' ')
}

/// The six cells of a mosaic character, and whether separated.
pub fn mosaic_cells(ch: char) -> Option<(u8, bool)> {
    let c = u32::from(ch);
    match c {
        _ if (MOSAIC..MOSAIC + 64).contains(&c) => Some(((c - MOSAIC) as u8, false)),
        _ if (SEPARATED..SEPARATED + 64).contains(&c) => Some(((c - SEPARATED) as u8, true)),
        _ => None,
    }
}

/// Decode one row as sent (7-bit characters; `None` for a parity error,
/// shown as a space) with its spacing attributes. `start`: the column the
/// bytes begin at (8 for a header's).
pub fn render_row(bytes: &[Option<u8>], start: usize, national: u8) -> Row {
    let mut row = [Cell::default(); COLUMNS];
    let (mut fg, mut bg) = (7u8, 0u8);
    let (mut graphics, mut separated, mut hold) = (false, false, false);
    let (mut double, mut flash, mut conceal) = (false, false, false);
    let mut held = ' ';
    for (i, b) in bytes.iter().enumerate() {
        let col = start + i;
        if col >= COLUMNS {
            break;
        }
        let c = b.unwrap_or(0x20);
        if c >= 0x20 {
            let ch = if graphics && !(0x40..0x60).contains(&c) {
                let m = mosaic(c, separated);
                held = m;
                m
            } else {
                g0(c, national)
            };
            row[col] = cell(ch, fg, bg, double, flash, conceal);
            continue;
        }
        // Set-at codes take effect in their own cell.
        match c {
            0x09 => flash = false,
            0x0c => {
                if double {
                    held = ' ';
                }
                double = false;
            }
            0x18 => conceal = true,
            0x19 => separated = false,
            0x1a => separated = true,
            0x1c => bg = 0,
            0x1d => bg = fg,
            0x1e => hold = true,
            _ => {}
        }
        let shown = if graphics && hold { held } else { ' ' };
        row[col] = cell(shown, fg, bg, double, flash, conceal);
        // Set-after codes take effect from the next cell.
        match c {
            0x00..=0x07 => {
                fg = c;
                if graphics {
                    held = ' ';
                }
                graphics = false;
                conceal = false;
            }
            0x08 => flash = true,
            0x0d => {
                if !double {
                    held = ' ';
                }
                double = true;
            }
            0x10..=0x17 => {
                fg = c - 0x10;
                if !graphics {
                    held = ' ';
                }
                graphics = true;
                conceal = false;
            }
            0x1f => hold = false,
            _ => {}
        }
    }
    row
}

fn cell(ch: char, fg: u8, bg: u8, double: bool, flash: bool, conceal: bool) -> Cell {
    let mut flags = 0;
    if double {
        flags |= DOUBLE;
    }
    if flash {
        flags |= FLASH;
    }
    if conceal {
        flags |= CONCEAL;
    }
    Cell { ch, fg, bg, flags }
}

/// After the rows are rendered: a row below one with double height shows
/// nothing of its own (its cells get [`BELOW`] and the background above).
pub fn apply_double_height(rows: &mut [Row]) {
    let mut r = 1;
    while r + 1 < rows.len().min(24) {
        if rows[r].iter().any(|c| c.flags & DOUBLE != 0) {
            let above = rows[r];
            for (c, a) in rows[r + 1].iter_mut().zip(above.iter()) {
                *c = Cell { ch: ' ', fg: a.fg, bg: a.bg, flags: BELOW };
            }
            r += 2;
        } else {
            r += 1;
        }
    }
}

/// A page as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub number: u16,
    /// The subpage shown (0: the page has none).
    pub sub: u16,
    /// The subpages there are (empty: none).
    pub subpages: Vec<u16>,
    pub rows: Vec<Row>,
    /// Fastext links: red, green, yellow, cyan (blue key), index.
    pub links: [Option<u16>; 5],
    pub subtitle: bool,
    /// Grows with each change of the page.
    pub version: u64,
}

/// One row for the API: 40 characters, and per cell one hex digit each of
/// foreground, background and flags.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RowJson {
    pub text: String,
    pub fg: String,
    pub bg: String,
    pub flags: String,
}

impl RowJson {
    pub fn of(row: &Row) -> Self {
        let hex = |v: u8| char::from_digit(u32::from(v & 15), 16).unwrap_or('0');
        RowJson {
            text: row.iter().map(|c| c.ch).collect(),
            fg: row.iter().map(|c| hex(c.fg)).collect(),
            bg: row.iter().map(|c| hex(c.bg)).collect(),
            flags: row.iter().map(|c| hex(c.flags)).collect(),
        }
    }
}

impl Page {
    /// The text of a row, mosaics as block characters (for a terminal).
    pub fn row_text(&self, r: usize) -> String {
        self.rows.get(r).map(|row| row.iter().map(|c| plain(c.ch)).collect()).unwrap_or_default()
    }
}

/// A character for plain text: a mosaic as the nearest block character.
pub fn plain(ch: char) -> char {
    match mosaic_cells(ch) {
        None => ch,
        Some((0, _)) => ' ',
        Some((63, _)) => '█',
        Some((m, _)) => {
            let top = m & 0b11 != 0;
            let bottom = m & 0b110000 != 0;
            match (top, bottom) {
                (true, false) => '▀',
                (false, true) => '▄',
                _ => '▒',
            }
        }
    }
}

/// A row of text (a header made by the player), white on black, from
/// column 0.
pub fn text_row(text: &str, fg: u8) -> Row {
    let mut row = [Cell::default(); COLUMNS];
    for (c, ch) in row.iter_mut().zip(text.chars()) {
        c.ch = ch;
        c.fg = fg;
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(s: &[u8]) -> Vec<Option<u8>> {
        s.iter().map(|b| Some(*b)).collect()
    }

    #[test]
    fn german_characters() {
        let row = render_row(&bytes(b"\x07Gr[\x5d\x7e\x7b \x40\x60"), 0, 1);
        let text: String = row.iter().take(10).map(|c| c.ch).collect();
        assert_eq!(text, " GrÄÜßä §°");
        assert_eq!(g0(0x23, 0), '£');
        assert_eq!(g0(0x7f, 1), '■');
    }

    #[test]
    fn colours_set_at_and_after() {
        // Red text, new background (red), then yellow text on red.
        let row = render_row(&bytes(b"\x01A\x1d\x03B\x1cC"), 0, 0);
        assert_eq!((row[0].ch, row[0].fg), (' ', 7));
        assert_eq!((row[1].ch, row[1].fg, row[1].bg), ('A', 1, 0));
        // New background is set-at: its own cell is red already.
        assert_eq!(row[2].bg, 1);
        // Yellow is set-after: its own cell keeps red.
        assert_eq!((row[3].fg, row[4].ch, row[4].fg, row[4].bg), (1, 'B', 3, 1));
        assert_eq!((row[5].bg, row[6].ch, row[6].bg), (0, 'C', 0));
    }

    #[test]
    fn mosaics_hold_and_blast_through() {
        // Graphics green: a full block, separated, blast-through capital,
        // then hold: the control cell shows the last mosaic.
        let row = render_row(&bytes(b"\x12\x7f\x1a\x7fA\x1e\x19 "), 0, 0);
        assert_eq!(mosaic_cells(row[1].ch), Some((63, false)));
        assert_eq!(row[1].fg, 2);
        assert_eq!(mosaic_cells(row[3].ch), Some((63, true)));
        assert_eq!(row[4].ch, 'A');
        assert_eq!(mosaic_cells(row[5].ch), Some((63, true)));
        // 0x20 in graphics: an empty mosaic.
        assert_eq!(mosaic_cells(row[7].ch), Some((0, false)));
        assert_eq!(mosaic(0x23, false), char::from_u32(MOSAIC + 3).unwrap());
        assert_eq!(mosaic(0x60, false), char::from_u32(MOSAIC + 32).unwrap());
    }

    #[test]
    fn double_height_flash_conceal() {
        let mut rows = vec![[Cell::default(); COLUMNS]; ROWS];
        rows[3] = render_row(&bytes(b"\x0dBIG\x0cx\x08F\x18H"), 0, 0);
        rows[4] = render_row(&bytes(b"lost"), 0, 0);
        apply_double_height(&mut rows);
        assert_eq!(rows[3][0].flags & DOUBLE, 0);
        assert_eq!(rows[3][1].flags, DOUBLE);
        assert_eq!(rows[3][4].flags & DOUBLE, 0);
        assert_eq!(rows[3][7].flags, FLASH);
        assert_eq!(rows[3][9].flags, FLASH | CONCEAL);
        assert!(rows[4].iter().all(|c| c.flags == BELOW && c.ch == ' '));
    }

    #[test]
    fn rows_for_the_api() {
        let row = render_row(&bytes(b"\x01A\x1d"), 0, 0);
        let j = RowJson::of(&row);
        assert_eq!(j.text.chars().count(), 40);
        assert_eq!(&j.fg[..3], "711");
        assert_eq!(&j.bg[..3], "001");
        assert_eq!(plain(char::from_u32(MOSAIC + 3).unwrap()), '▀');
    }
}
