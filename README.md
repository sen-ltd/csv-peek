# csv-peek

> A small Rust CLI that prints CSV files in the terminal as **aligned, color-coded tables**. RFC 4180-conformant parser, type inference per column, sub-1 MB Alpine binary, single dependency.

![csv-peek rendering an 8-row CSV with id (cyan, right-aligned), name (text), email, signup_date (yellow), active (magenta), balance (cyan), note (text). Header bold, box-drawing borders, summary line "8 rows, 7 cols  (comma delimiter, color)" below.](./assets/screenshot.png)

```sh
$ csv-peek customers.csv
```

`cat customers.csv` and your eyes glaze over. `csv-peek customers.csv` and the columns line up, numbers right-align, dates are yellow, booleans are magenta, the comma in `"hello, world"` doesn't break alignment because the parser actually understands quoting.

## Install

```sh
git clone https://github.com/sen-ltd/csv-peek
cd csv-peek
cargo build --release
./target/release/csv-peek <some-file.csv>
```

Or via Docker (no Rust needed):

```sh
docker build -t csv-peek .
docker run --rm -v "$(pwd)":/data -t csv-peek customers.csv
```

The `-t` flag is needed so the container sees a TTY and emits ANSI color. Without it `csv-peek` auto-disables color (the same logic that fires when you pipe to `less`).

## Usage

```
csv-peek <FILE> [--limit N] [--max-col-width W] [--delim CHAR]
                [--no-color] [--ascii] [--no-header]
```

- `<FILE>` — path to a CSV. Pass `-` for stdin.
- `--limit N` — how many body rows to render (default 100). `0` disables the cap.
- `--max-col-width W` — truncate long values past `W` cells with `…` (default 30).
- `--delim CHAR` — set the field delimiter explicitly. Without this we sniff the first line for `,` `\t` `;` `|`.
- `--no-color` — disable ANSI escape codes. Auto-applied when stdout isn't a TTY or when `NO_COLOR` is set.
- `--ascii` — use plain `+ | -` borders instead of Unicode box-drawing.
- `--no-header` — treat the first row as data; columns get auto-named `col1`, `col2`, …

Examples:

```sh
csv-peek customers.csv                        # auto-detect everything
csv-peek customers.tsv --delim '\t'           # explicit tab delimiter
csv-peek bigfile.csv -n 20 -w 16              # 20 rows, narrow columns
csv-peek - < piped.csv                        # read stdin
NO_COLOR=1 csv-peek file.csv                  # respect NO_COLOR env var
csv-peek file.csv | less -R                   # auto-disables color (not a TTY)
```

## Why the parser is hand-rolled

The Rust ecosystem has a mature [`csv`](https://crates.io/crates/csv) crate, and for production work that's the right answer. The parser here is hand-rolled for two reasons:

1. **The dependency tree** stays at one entry: `clap`. The whole binary builds in 9 seconds and weighs ~600 KB stripped.
2. **The state machine is the article**. RFC 4180 is short — four rules — and walking through "what do `\r\n`, `""`, and `"foo"\nbar` actually mean" by hand is more useful than a `csv::Reader::from_path` call.

The four states (`Start`, `Unquoted`, `Quoted`, `QuotedQuote`) live in `src/csv.rs` and handle:

- Comma-separated, tab-separated, semicolon, pipe (auto-sniffed from first line)
- LF, CR, and CRLF record separators (mixed in the same file is fine)
- Quoted fields with embedded commas, embedded newlines, embedded quotes (`""` for a literal `"`)
- Unicode pass-through (no UTF-8 decoding inside the loop; we just pass bytes through and let downstream do `String::from_utf8_lossy` once)
- Recovery from malformed input (`"foo"bar\n` parses to `foobar` rather than failing the whole file)

## Type inference

Each column gets one of `Empty / Bool / Int / Float / Date / Text`, picked by widening across the body sample. The hierarchy is `Empty < Bool < Int < Float < Date < Text` — once any value forces `Text`, the column stays `Text`. Empty values are absorbed (a column of `["", "1", "", "2"]` is still `Int`); int-then-float promotes to float.

The renderer uses the inferred type to:

- **Right-align** numbers (`Int`, `Float`).
- **Color-code** values: cyan for numbers, yellow for dates, magenta for booleans, dim grey for empty cells, default for text.

## House style

- **Single dep**: `clap = "4"` with the derive feature. Everything else (CSV parsing, type inference, ANSI rendering, terminal detection) is in-tree.
- **Hand-rolled ANSI**: a `Palette` struct with accessors that return `&'static str` — the empty string when color is disabled, so hot loops never branch on a flag.
- **`std::io::IsTerminal`** for TTY detection (no `atty` crate).
- **`Box<dyn Error>`** for errors, no `anyhow` / `thiserror`.
- **Tight release profile**: `strip`, `lto`, `codegen-units = 1`, `opt-level = "z"`, `panic = "abort"`. Sub-1 MB stripped binary.

## Tests

```sh
cargo test
```

51 tests:

- **34 unit tests** across `src/csv.rs`, `src/types.rs`, `src/render.rs` — RFC 4180 edge cases, type inference boundaries, palette accessor outputs, padding and truncation helpers.
- **17 integration tests** in `tests/integration.rs` using `assert_cmd` + `predicates` — every CLI flag, fixture-based CSV variants, error paths, `NO_COLOR` env honoring, Unicode passthrough.

## License

MIT — see [LICENSE](./LICENSE).

<!-- sen-publish:links -->
## Links

- 📝 記事: https://qiita.com/sen-ltd/items/b7b99702247242bee0c3
- 📝 dev.to: https://dev.to/sendotltd/csv-peek-a-700-line-rust-cli-that-pretty-prints-csv-in-the-terminal-with-a-hand-rolled-rfc-4180-hcb
<!-- /sen-publish:links -->
