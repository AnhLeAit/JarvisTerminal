//! Phân tích chuỗi có mã SGR từ lõi (cổng từ ANSI.swift) thành các đoạn chữ theo lưới ô.

use unicode_width::UnicodeWidthChar;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Col {
    Idx(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Style {
    pub fg: Option<Col>,
    pub bg: Option<Col>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub inverse: bool,
}

#[derive(Clone, Debug)]
pub struct Run {
    pub text: String,
    pub style: Style,
    /// Cột (ô) bắt đầu và số ô chiếm.
    pub col: usize,
    pub cols: usize,
}

pub fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

pub fn display_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

fn apply(params: &str, st: &mut Style) {
    let p: Vec<u32> = if params.is_empty() { vec![0] } else { params.split(';').map(|x| x.parse().unwrap_or(0)).collect() };
    let mut i = 0;
    while i < p.len() {
        let n = p[i];
        match n {
            0 => *st = Style::default(),
            1 => st.bold = true,
            3 => st.italic = true,
            4 => st.underline = true,
            7 => st.inverse = true,
            22 => st.bold = false,
            23 => st.italic = false,
            24 => st.underline = false,
            27 => st.inverse = false,
            30..=37 => st.fg = Some(Col::Idx((n - 30) as u8)),
            90..=97 => st.fg = Some(Col::Idx((n - 90 + 8) as u8)),
            39 => st.fg = None,
            40..=47 => st.bg = Some(Col::Idx((n - 40) as u8)),
            100..=107 => st.bg = Some(Col::Idx((n - 100 + 8) as u8)),
            49 => st.bg = None,
            38 | 48 => {
                let mut col = None;
                if i + 2 < p.len() && p[i + 1] == 5 {
                    col = Some(Col::Idx(p[i + 2] as u8));
                    i += 2;
                } else if i + 4 < p.len() && p[i + 1] == 2 {
                    col = Some(Col::Rgb(p[i + 2] as u8, p[i + 3] as u8, p[i + 4] as u8));
                    i += 4;
                }
                if n == 38 {
                    st.fg = col
                } else {
                    st.bg = col
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// Tách thành từng dòng, mỗi dòng là các đoạn cùng kiểu.
pub fn parse_lines(s: &str) -> Vec<Vec<Run>> {
    fn flush(lines: &mut [Vec<Run>], buf: &mut String, st: &Style, col: &mut usize) {
        if buf.is_empty() {
            return;
        }
        let w = display_width(buf);
        lines.last_mut().unwrap().push(Run { text: std::mem::take(buf), style: st.clone(), col: *col, cols: w });
        *col += w;
    }

    let mut lines: Vec<Vec<Run>> = vec![vec![]];
    let mut st = Style::default();
    let mut buf = String::new();
    let mut col = 0usize;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\x1b' && i + 1 < chars.len() && chars[i + 1] == '[' {
            let mut j = i + 2;
            let mut params = String::new();
            while j < chars.len() && !('\u{40}'..='\u{7e}').contains(&chars[j]) {
                params.push(chars[j]);
                j += 1;
            }
            if j < chars.len() && chars[j] == 'm' {
                flush(&mut lines, &mut buf, &st, &mut col);
                apply(&params, &mut st);
            }
            i = j + 1;
            continue;
        }
        if c == '\n' {
            flush(&mut lines, &mut buf, &st, &mut col);
            lines.push(vec![]);
            col = 0;
        } else {
            buf.push(c);
        }
        i += 1;
    }
    flush(&mut lines, &mut buf, &st, &mut col);
    lines
}

const DARK: [u32; 16] = [0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff];
const LIGHT: [u32; 16] = [0x000000, 0xcd3131, 0x107c10, 0x949800, 0x0451a5, 0xbc05bc, 0x0598bc, 0x555555, 0x666666, 0xcd3131, 0x13a10e, 0xb5ba00, 0x0451a5, 0xbc05bc, 0x0598bc, 0xa5a5a5];

/// Chữ xám (palette 8, dải xám 232-255, rgb xám) hay mờ khó đọc: sáng thêm 50% trên nền tối, đậm thêm 50% trên nền sáng.
fn readable(v: (u8, u8, u8), dark: bool) -> (u8, u8, u8) {
    let (r, g, b) = (v.0 as f32 / 255.0, v.1 as f32 / 255.0, v.2 as f32 / 255.0);
    if r.max(g).max(b) - r.min(g).min(b) >= 0.06 {
        return v;
    }
    let lum = (r + g + b) / 3.0;
    let k = if dark && lum > 0.05 && lum < 0.75 {
        1.5
    } else if !dark && lum > 0.3 && lum < 0.88 {
        0.5
    } else {
        return v;
    };
    let f = |x: u8| (x as f32 * k).min(255.0) as u8;
    (f(v.0), f(v.1), f(v.2))
}

pub fn rgb(c: Col, dark: bool) -> (u8, u8, u8) {
    readable(raw_rgb(c, dark), dark)
}

fn raw_rgb(c: Col, dark: bool) -> (u8, u8, u8) {
    match c {
        Col::Rgb(r, g, b) => (r, g, b),
        Col::Idx(n) if n < 16 => {
            let v = if dark { DARK[n as usize] } else { LIGHT[n as usize] };
            ((v >> 16) as u8, (v >> 8) as u8, v as u8)
        }
        Col::Idx(n) if n < 232 => {
            let k = n as u32 - 16;
            let lv = |x: u32| if x == 0 { 0 } else { (55 + 40 * x) as u8 };
            (lv(k / 36), lv((k / 6) % 6), lv(k % 6))
        }
        Col::Idx(n) => {
            let g = (8 + 10 * (n as u32 - 232)) as u8;
            (g, g, g)
        }
    }
}

/// Màu cuối cùng (chữ, nền) sau khi áp inverse; chữ quá gần màu nền được kéo về mặc định để luôn đọc được.
pub fn resolve(st: &Style, dark: bool, default_fg: (u8, u8, u8), default_bg: (u8, u8, u8)) -> ((u8, u8, u8), Option<(u8, u8, u8)>) {
    let mut f = st.fg.map(|c| rgb(c, dark));
    let mut b = st.bg.map(|c| rgb(c, dark));
    if let (Some(v), None) = (f, b) {
        let lum = (0.2126 * v.0 as f32 + 0.7152 * v.1 as f32 + 0.0722 * v.2 as f32) / 255.0;
        if (dark && lum < 0.12) || (!dark && lum > 0.88) {
            f = None;
        }
    }
    if st.inverse {
        std::mem::swap(&mut f, &mut b);
        if f.is_none() {
            f = Some(default_bg);
        }
        if b.is_none() {
            b = Some(default_fg);
        }
    }
    (f.unwrap_or(default_fg), b)
}

pub fn plain(line: &[Run]) -> String {
    line.iter().map(|r| r.text.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_styles_and_columns() {
        let l = parse_lines("ab\x1b[31mcd\x1b[0me\nxy");
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].len(), 3);
        assert_eq!(l[0][1].style.fg, Some(Col::Idx(1)));
        assert_eq!((l[0][2].col, l[0][2].cols), (4, 1));
        assert_eq!(plain(&l[1]), "xy");
    }

    #[test]
    fn wide_chars_take_two_cells() {
        let l = parse_lines("漢a");
        assert_eq!(l[0][0].cols, 3);
    }
}
