use assert_cmd::Command;
use predicates::prelude::*;
use std::io::Write;

fn fixture(content: &str) -> tempfile::NamedTempFile {
    let mut f = tempfile::Builder::new()
        .suffix(".csv")
        .tempfile()
        .unwrap();
    f.write_all(content.as_bytes()).unwrap();
    f
}

fn cli() -> Command {
    let mut c = Command::cargo_bin("csv-peek").unwrap();
    c.env("NO_COLOR", "1");
    c
}

#[test]
fn renders_basic_csv() {
    let f = fixture("name,age\nAlice,30\nBob,25\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .assert()
        .success()
        .stdout(predicate::str::contains("name"))
        .stdout(predicate::str::contains("Alice"))
        .stdout(predicate::str::contains("Bob"));
}

#[test]
fn fails_when_file_does_not_exist() {
    cli()
        .arg("/path/that/does/not/exist.csv")
        .assert()
        .failure()
        .stderr(predicate::str::contains("csv-peek:"));
}

#[test]
fn fails_when_input_is_empty() {
    let f = fixture("");
    cli()
        .arg(f.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("no rows"));
}

#[test]
fn handles_quoted_fields_with_commas() {
    let f = fixture("name,bio\nAlice,\"hello, world\"\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .assert()
        .success()
        .stdout(predicate::str::contains("hello, world"));
}

#[test]
fn handles_escaped_quotes() {
    let f = fixture("text\n\"she said \"\"hi\"\"\"\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .assert()
        .success()
        .stdout(predicate::str::contains(r#"she said "hi""#));
}

#[test]
fn auto_detects_tab_delimiter() {
    let f = fixture("name\tage\nAlice\t30\nBob\t25\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .assert()
        .success()
        .stdout(predicate::str::contains("Alice"))
        .stdout(predicate::str::contains("Bob"))
        .stdout(predicate::str::contains("tab delimiter"));
}

#[test]
fn explicit_delim_overrides_sniff() {
    let f = fixture("a;b;c\n1;2;3\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .arg("--delim")
        .arg(";")
        .assert()
        .success()
        .stdout(predicate::str::contains("semicolon"));
}

#[test]
fn limit_truncates_displayed_rows() {
    let f = fixture("n\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n");
    let assert = cli()
        .arg(f.path())
        .arg("--ascii")
        .arg("--limit")
        .arg("3")
        .assert()
        .success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    // 3 body rows + summary "3 rows"
    assert!(out.contains("3 rows"));
}

#[test]
fn no_header_synthesizes_col_names() {
    let f = fixture("Alice,30\nBob,25\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .arg("--no-header")
        .assert()
        .success()
        .stdout(predicate::str::contains("col1"))
        .stdout(predicate::str::contains("col2"))
        .stdout(predicate::str::contains("Alice"));
}

#[test]
fn unicode_borders_used_by_default() {
    let f = fixture("a,b\n1,2\n");
    let assert = cli().arg(f.path()).assert().success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(out.contains('│'));
}

#[test]
fn ascii_flag_uses_pipes() {
    let f = fixture("a,b\n1,2\n");
    let assert = cli().arg(f.path()).arg("--ascii").assert().success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(out.contains('|'));
    assert!(!out.contains('│'));
}

#[test]
fn no_color_disables_escape_sequences() {
    let f = fixture("a,b\n1,2\n");
    let assert = cli().arg(f.path()).arg("--ascii").arg("--no-color").assert().success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(!out.contains("\x1b["));
}

#[test]
fn no_color_env_disables_escape_sequences() {
    let f = fixture("a,b\n1,2\n");
    let assert = Command::cargo_bin("csv-peek")
        .unwrap()
        .arg(f.path())
        .arg("--ascii")
        .env("NO_COLOR", "1")
        .assert()
        .success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(!out.contains("\x1b["));
}

#[test]
fn truncates_wide_columns_with_ellipsis() {
    let f = fixture("text\nthis is a fairly long string that should get truncated\n");
    let assert = cli()
        .arg(f.path())
        .arg("--ascii")
        .arg("--max-col-width")
        .arg("10")
        .assert()
        .success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(out.contains('…'));
}

#[test]
fn shows_total_row_and_column_counts_in_summary() {
    let f = fixture("a,b,c\n1,2,3\n4,5,6\n7,8,9\n");
    let assert = cli().arg(f.path()).arg("--ascii").assert().success();
    let out = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    assert!(out.contains("3 rows, 3 cols"));
}

#[test]
fn handles_unicode_data() {
    let f = fixture("name,city\nアリス,東京\n佐藤,大阪\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .assert()
        .success()
        .stdout(predicate::str::contains("アリス"))
        .stdout(predicate::str::contains("東京"));
}

#[test]
fn parses_quoted_field_with_embedded_newline() {
    let f = fixture("a,b\n\"one\ntwo\",ok\n");
    cli()
        .arg(f.path())
        .arg("--ascii")
        .assert()
        .success()
        .stdout(predicate::str::contains("one"));
}
