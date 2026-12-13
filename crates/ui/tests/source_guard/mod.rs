//! A comment- and literal-blanking lexer for source-level wiring guards (bug-log `#213`, test
//! L5 in `forward_launch_config.rs`; shared since bug-log `#224`, test W1 in
//! `activity_tape_lab_run.rs`).
//!
//! NOT a cargo target: cargo auto-discovers `tests/*.rs` and `tests/*/main.rs` only, so this
//! `mod.rs` is compiled into each test binary that includes it with
//! `#[path = "source_guard/mod.rs"] mod source_guard;` (precedent:
//! `tests/yahoo_arm_support/mod.rs`). Included by `forward_launch_config.rs`,
//! `activity_tape_lab_run.rs`, `session_log_replays_66_a4.rs` (bug-log `#259`, its W1),
//! `lab_run_mirror_keying.rs` (bug-log `#246`, W1/W2), `activity_tape_training_run.rs`
//! (bug-log `#263`, its W1), `lab_run_request_guard.rs` (bug-log `#279`, its W1) and
//! `forward_launch_ticket.rs` (bug-log `#244`, W1/W2).
//!
//! A guard that reads a source file with `include_str!` and matches needles in it must not
//! match its needles inside comments or literals (bug-log `#238`: a source scan that matched its
//! own needles). [`code_only`] blanks both and keeps every newline, so a match keeps its line.

#![allow(dead_code)]

/// `src` with every comment and every string and char literal blanked to spaces.
/// Newlines are kept, so line numbers hold. A small Rust lexer, enough for this
/// guard: line comments, nested block comments, `"…"` and `b"…"` strings with
/// escapes, raw strings (`r"…"`, `r#"…"#`, `br#"…"#`) and char literals (`'x'`,
/// `'\n'`, `'"'`), told apart from lifetimes (`'a`, `'_`). A raw identifier
/// (`r#name`) is code and stays.
pub fn code_only(src: &str) -> String {
    fn blank(out: &mut String, ch: char) {
        out.push(if ch == '\n' { '\n' } else { ' ' });
    }
    let c: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied();
        // A line comment, to the end of the line.
        if ch == '/' && next == Some('/') {
            while i < c.len() && c[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        // A block comment, nested.
        if ch == '/' && next == Some('*') {
            let mut depth = 0usize;
            while i < c.len() {
                if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    blank(&mut out, c[i]);
                    i += 1;
                }
            }
            continue;
        }
        // A raw string: `r`, or `br`, then hashes, then a quote.
        let after_ident = i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_');
        if !after_ident && (ch == 'r' || (ch == 'b' && next == Some('r'))) {
            let mut j = if ch == 'b' { i + 2 } else { i + 1 };
            let mut hashes = 0;
            while c.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if c.get(j) == Some(&'"') {
                while i <= j {
                    blank(&mut out, c[i]);
                    i += 1;
                }
                while i < c.len() {
                    if c[i] == '"' && (1..=hashes).all(|h| c.get(i + h) == Some(&'#')) {
                        for _ in 0..=hashes {
                            out.push(' ');
                        }
                        i += 1 + hashes;
                        break;
                    }
                    blank(&mut out, c[i]);
                    i += 1;
                }
                continue;
            }
        }
        // A string, with escapes (a `b` prefix stays as code).
        if ch == '"' {
            out.push(' ');
            i += 1;
            while i < c.len() {
                if c[i] == '\\' {
                    blank(&mut out, c[i]);
                    if let Some(&e) = c.get(i + 1) {
                        blank(&mut out, e);
                    }
                    i += 2;
                } else if c[i] == '"' {
                    out.push(' ');
                    i += 1;
                    break;
                } else {
                    blank(&mut out, c[i]);
                    i += 1;
                }
            }
            continue;
        }
        // A char literal: `'\…'` or `'x'`. Anything else after a `'` is a
        // lifetime or a label, which is code.
        if ch == '\'' {
            let end = if next == Some('\\') {
                (i + 3..c.len()).find(|&k| c[k] == '\'')
            } else if c.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            if let Some(end) = end {
                while i <= end {
                    blank(&mut out, c[i]);
                    i += 1;
                }
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}
