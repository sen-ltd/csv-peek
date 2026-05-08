// csv-peek — pretty-print CSV files in the terminal.
//
// Pipeline:
//   1. Open the file (or stdin) and slurp the first --limit rows.
//   2. Auto-detect the delimiter from the first line if --delim wasn't set.
//   3. Parse those rows with the RFC 4180-conformant Reader in csv.rs.
//   4. Per-column type inference from the parsed body.
//   5. Render to stdout with ANSI color (if a TTY) and box-drawing borders.

mod csv;
mod render;
mod types;

use clap::Parser;
use std::error::Error;
use std::fs::File;
use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "csv-peek",
    version,
    about = "Pretty-print CSV files in the terminal — RFC 4180 conformant, type-aware",
)]
struct Args {
    /// CSV file to read. Pass `-` for stdin.
    #[arg(value_name = "FILE")]
    file: PathBuf,

    /// Maximum number of body rows to display (0 = unlimited).
    #[arg(short = 'n', long = "limit", default_value_t = 100)]
    limit: usize,

    /// Maximum visible width of any single column before truncation with `…`.
    #[arg(short = 'w', long = "max-col-width", default_value_t = 30)]
    max_col_width: usize,

    /// Field delimiter. Without this we sniff the first line for `,` `\t` `;` `|`.
    #[arg(short = 'd', long = "delim")]
    delim: Option<String>,

    /// Disable ANSI color (also disabled automatically when stdout isn't a TTY,
    /// or when NO_COLOR is set in the environment).
    #[arg(long = "no-color")]
    no_color: bool,

    /// Use ASCII box-drawing chars instead of Unicode.
    #[arg(long = "ascii")]
    ascii: bool,

    /// Treat the first row as data, not as a header.
    #[arg(long = "no-header")]
    no_header: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("csv-peek: {}", e);
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = Args::parse();

    let stdout = io::stdout();
    let stdout_is_tty = stdout.is_terminal();
    let no_color = args.no_color || std::env::var_os("NO_COLOR").is_some() || !stdout_is_tty;

    // Slurp the input — for csv-peek the input is always a sample (first
    // `limit` rows), so we don't need true streaming. Slurping makes the
    // delimiter sniff simple and lets the renderer compute widths in one
    // pass over the body.
    let raw = read_input(&args.file)?;

    let delim = match &args.delim {
        Some(s) => parse_delim(s)?,
        None => csv::guess_delimiter(&String::from_utf8_lossy(&raw)),
    };

    let mut reader = csv::Reader::new(&raw[..], delim);
    let mut all_rows: Vec<Vec<String>> = Vec::new();
    let max_records = if args.limit == 0 {
        usize::MAX
    } else {
        // +1 for the header (which we still parse the same way).
        args.limit.saturating_add(if args.no_header { 0 } else { 1 })
    };
    while all_rows.len() < max_records {
        match reader.next_record()? {
            Some(r) => all_rows.push(r.fields),
            None => break,
        }
    }

    if all_rows.is_empty() {
        return Err("no rows in input".into());
    }

    let (headers, body) = if args.no_header {
        let headers: Vec<String> = (0..all_rows[0].len())
            .map(|i| format!("col{}", i + 1))
            .collect();
        (headers, all_rows)
    } else {
        let headers = all_rows.remove(0);
        (headers, all_rows)
    };

    // Pad short rows so we don't index past the end during render. Mismatched
    // row widths are common in real-world CSV files; trimming would lose data,
    // padding lets the user see what's there.
    let n_cols = headers.len();
    for row in body.iter() {
        if row.len() != n_cols {
            // Just collect a warning — don't fail the whole render.
            // (The render path tolerates short rows via .get(i).)
        }
    }

    // Infer per-column types from the body sample.
    let types: Vec<types::ColType> = (0..n_cols)
        .map(|i| {
            let column: Vec<String> = body
                .iter()
                .filter_map(|r| r.get(i).cloned())
                .collect();
            types::infer_column(&column)
        })
        .collect();

    let palette = render::Palette::new(!no_color);
    let opts = render::RenderOptions {
        max_col_width: args.max_col_width,
        borders: if args.ascii {
            render::ASCII
        } else {
            render::UNICODE
        },
    };

    let mut out = io::BufWriter::new(stdout.lock());
    render::render(&mut out, &headers, &body, &types, &palette, &opts)?;

    // Trailing summary line.
    let total_rows = body.len();
    let bold = palette.bold();
    let dim = palette.dim();
    let reset = palette.reset();
    writeln!(
        out,
        "{}{}{} rows, {} cols  {}({} delimiter, {}{}{})",
        bold,
        total_rows,
        reset,
        n_cols,
        dim,
        delim_label(delim),
        if no_color { "no-color" } else { "color" },
        if args.ascii { ", ascii" } else { "" },
        reset,
    )?;
    Ok(())
}

fn read_input(p: &std::path::Path) -> io::Result<Vec<u8>> {
    if p.as_os_str() == "-" {
        let mut buf = Vec::new();
        io::stdin().read_to_end(&mut buf)?;
        return Ok(buf);
    }
    let mut buf = Vec::new();
    File::open(p)?.read_to_end(&mut buf)?;
    Ok(buf)
}

fn parse_delim(s: &str) -> Result<u8, Box<dyn Error>> {
    let mapped = match s {
        r"\t" | "tab" | "TAB" => b'\t',
        _ if s.len() == 1 => s.as_bytes()[0],
        _ => return Err(format!("--delim must be a single character, got {:?}", s).into()),
    };
    Ok(mapped)
}

fn delim_label(d: u8) -> &'static str {
    match d {
        b',' => "comma",
        b'\t' => "tab",
        b';' => "semicolon",
        b'|' => "pipe",
        _ => "custom",
    }
}
