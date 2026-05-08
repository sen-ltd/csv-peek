// Table rendering with ANSI color and Unicode box-drawing.
//
// The Palette pattern from #137 hexview: every accessor returns a
// &'static str that's empty when color is disabled. Hot paths don't
// branch on a `disabled` flag; they just emit zero-length escape codes
// and the terminal sees nothing.

use crate::types::ColType;
use std::io::{self, Write};

pub struct Palette {
    enabled: bool,
}

impl Palette {
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }
    pub fn reset(&self) -> &'static str {
        if self.enabled { "\x1b[0m" } else { "" }
    }
    pub fn bold(&self) -> &'static str {
        if self.enabled { "\x1b[1m" } else { "" }
    }
    pub fn dim(&self) -> &'static str {
        if self.enabled { "\x1b[2m" } else { "" }
    }
    pub fn cyan(&self) -> &'static str {
        if self.enabled { "\x1b[36m" } else { "" }
    }
    pub fn yellow(&self) -> &'static str {
        if self.enabled { "\x1b[33m" } else { "" }
    }
    pub fn magenta(&self) -> &'static str {
        if self.enabled { "\x1b[35m" } else { "" }
    }
}

fn color_for<'p>(p: &'p Palette, t: ColType, value: &str) -> &'p str {
    if value.trim().is_empty() {
        return p.dim();
    }
    match t {
        ColType::Int | ColType::Float => p.cyan(),
        ColType::Date => p.yellow(),
        ColType::Bool => p.magenta(),
        ColType::Empty | ColType::Text => "",
    }
}

/// Visible-width-ish character count. Treats ASCII as 1, all other
/// characters as 1 too — we don't try to be wcwidth-correct because
/// the terminal will ultimately decide and the user's locale is the
/// authority. A fully-correct version would link to a wcwidth table,
/// which doubles the binary size for marginal gain on common data.
fn vis_width(s: &str) -> usize {
    s.chars().count()
}

/// Truncate `s` so its visible width is at most `max`. Replaces the
/// trailing characters with `…` (one cell). Returns the original string
/// untouched when it already fits.
fn truncate(s: &str, max: usize) -> String {
    let w = vis_width(s);
    if w <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let take = max.saturating_sub(1);
    let mut out: String = s.chars().take(take).collect();
    out.push('…');
    out
}

#[derive(Clone, Copy)]
pub struct Borders {
    pub h: char,
    pub v: char,
    pub tl: char,
    pub tr: char,
    pub bl: char,
    pub br: char,
    pub ml: char,
    pub mr: char,
    pub mc: char,
    pub tc: char,
    pub bc: char,
}

pub const UNICODE: Borders = Borders {
    h: '─',
    v: '│',
    tl: '┌',
    tr: '┐',
    bl: '└',
    br: '┘',
    ml: '├',
    mr: '┤',
    mc: '┼',
    tc: '┬',
    bc: '┴',
};

pub const ASCII: Borders = Borders {
    h: '-',
    v: '|',
    tl: '+',
    tr: '+',
    bl: '+',
    br: '+',
    ml: '+',
    mr: '+',
    mc: '+',
    tc: '+',
    bc: '+',
};

pub struct RenderOptions {
    pub max_col_width: usize,
    pub borders: Borders,
}

/// Render a header + body of rows to `w`. `widths` and `types` must have
/// the same length and be at least as long as every row.
pub fn render(
    w: &mut dyn Write,
    headers: &[String],
    rows: &[Vec<String>],
    types: &[ColType],
    palette: &Palette,
    opts: &RenderOptions,
) -> io::Result<()> {
    let n = headers.len();
    let widths = compute_widths(headers, rows, opts.max_col_width);
    let b = opts.borders;

    // Top border.
    write_separator(w, &widths, b, b.tl, b.tc, b.tr)?;
    // Header row.
    write!(w, "{}", b.v)?;
    for (i, h) in headers.iter().enumerate() {
        let truncated = truncate(h, widths[i]);
        let padded = pad(&truncated, widths[i], false);
        write!(w, " {}{}{}{} {}", palette.bold(), padded, palette.reset(), "", b.v)?;
    }
    writeln!(w)?;
    // Header divider.
    write_separator(w, &widths, b, b.ml, b.mc, b.mr)?;

    // Body.
    for row in rows {
        write!(w, "{}", b.v)?;
        for i in 0..n {
            let raw = row.get(i).map(|s| s.as_str()).unwrap_or("");
            let truncated = truncate(raw, widths[i]);
            let pad_right = !types[i].align_right();
            let padded = pad(&truncated, widths[i], !pad_right);
            let col = color_for(palette, types[i], raw);
            write!(w, " {}{}{} {}", col, padded, palette.reset(), b.v)?;
        }
        writeln!(w)?;
    }

    // Bottom border.
    write_separator(w, &widths, b, b.bl, b.bc, b.br)?;
    Ok(())
}

/// Pad `s` to `target` visible cells. `right_align=true` pads on the left.
fn pad(s: &str, target: usize, right_align: bool) -> String {
    let w = vis_width(s);
    if w >= target {
        return s.to_string();
    }
    let spaces = " ".repeat(target - w);
    if right_align {
        format!("{}{}", spaces, s)
    } else {
        format!("{}{}", s, spaces)
    }
}

fn compute_widths(headers: &[String], rows: &[Vec<String>], max_col: usize) -> Vec<usize> {
    let n = headers.len();
    let mut widths: Vec<usize> = headers.iter().map(|h| vis_width(h)).collect();
    for row in rows {
        for i in 0..n {
            if let Some(v) = row.get(i) {
                let w = vis_width(v);
                if w > widths[i] {
                    widths[i] = w;
                }
            }
        }
    }
    for w in widths.iter_mut() {
        if *w > max_col {
            *w = max_col;
        }
        if *w == 0 {
            *w = 1; // never zero-width
        }
    }
    widths
}

fn write_separator(
    w: &mut dyn Write,
    widths: &[usize],
    b: Borders,
    left: char,
    middle: char,
    right: char,
) -> io::Result<()> {
    write!(w, "{}", left)?;
    for (i, &width) in widths.iter().enumerate() {
        for _ in 0..(width + 2) {
            write!(w, "{}", b.h)?;
        }
        let sep = if i + 1 == widths.len() { right } else { middle };
        write!(w, "{}", sep)?;
    }
    writeln!(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rs: &[&[&str]]) -> Vec<Vec<String>> {
        rs.iter()
            .map(|r| r.iter().map(|s| s.to_string()).collect())
            .collect()
    }

    fn render_to_string(
        headers: &[&str],
        rs: &[&[&str]],
        types: &[ColType],
        unicode: bool,
        color: bool,
    ) -> String {
        let palette = Palette::new(color);
        let opts = RenderOptions {
            max_col_width: 30,
            borders: if unicode { UNICODE } else { ASCII },
        };
        let hdrs: Vec<String> = headers.iter().map(|s| s.to_string()).collect();
        let body = rows(rs);
        let mut buf: Vec<u8> = Vec::new();
        render(&mut buf, &hdrs, &body, types, &palette, &opts).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn renders_a_simple_table_in_ascii_mode() {
        let out = render_to_string(
            &["name", "age"],
            &[&["Alice", "30"], &["Bob", "25"]],
            &[ColType::Text, ColType::Int],
            false,
            false,
        );
        assert!(out.contains("name"));
        assert!(out.contains("Alice"));
        assert!(out.contains("|"));
        assert!(!out.contains('│')); // no unicode chars
    }

    #[test]
    fn renders_unicode_borders() {
        let out = render_to_string(
            &["a"],
            &[&["x"]],
            &[ColType::Text],
            true,
            false,
        );
        assert!(out.contains('│'));
        assert!(out.contains('─'));
    }

    #[test]
    fn aligns_numbers_to_the_right() {
        let out = render_to_string(
            &["age"],
            &[&["3"], &["100"]],
            &[ColType::Int],
            false,
            false,
        );
        // The "3" should have a leading space so it lines up under the "100".
        assert!(out.contains("|   3 |"));
        assert!(out.contains("| 100 |"));
    }

    #[test]
    fn truncates_long_values_with_ellipsis() {
        let palette = Palette::new(false);
        let opts = RenderOptions { max_col_width: 5, borders: ASCII };
        let mut buf: Vec<u8> = Vec::new();
        let headers = vec!["s".to_string()];
        let body = vec![vec!["abcdefghij".to_string()]];
        render(&mut buf, &headers, &body, &[ColType::Text], &palette, &opts).unwrap();
        let out = String::from_utf8(buf).unwrap();
        assert!(out.contains("abcd…"));
    }

    #[test]
    fn empty_palette_emits_no_escape_codes() {
        let p = Palette::new(false);
        assert_eq!(p.bold(), "");
        assert_eq!(p.cyan(), "");
        assert_eq!(p.reset(), "");
    }

    #[test]
    fn enabled_palette_emits_escape_codes() {
        let p = Palette::new(true);
        assert_eq!(p.bold(), "\x1b[1m");
        assert_eq!(p.cyan(), "\x1b[36m");
        assert_eq!(p.reset(), "\x1b[0m");
    }

    #[test]
    fn truncate_helper_preserves_short_strings() {
        assert_eq!(truncate("hi", 10), "hi");
    }

    #[test]
    fn truncate_helper_replaces_tail_with_ellipsis() {
        assert_eq!(truncate("abcdefghij", 5), "abcd…");
    }

    #[test]
    fn truncate_handles_unicode() {
        assert_eq!(truncate("こんにちは世界", 4), "こんに…");
    }
}
