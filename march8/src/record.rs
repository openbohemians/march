//! Styles of March text (doc/design/VIEWS.md 14): the same program written
//! two ways, each read back as the other. `code` is March as the store
//! writes it; `record` is a YAML 2.0 stream (Thomas's proposal, trans/yaml2),
//! each word a mapping of the page's columns, `names`, `takes`, `context`,
//! `leaves`, `body` and `comment`, what its clauses share written once and
//! what they do not under `clauses:`.
//!
//! The record is a subset of YAML 2.0: block mappings and sequences, plain,
//! double-quoted and literal block scalars, comments and blank lines. Its
//! comments are standalone `--` comments and its blank lines blank lines, so
//! march8's reader keeps both (YAML 2.0 section 11 lets a tool keep them).
//! Anything else is refused, saying what. A clause the fields cannot hold
//! exactly as written keeps its text whole, `text:`, so nothing is lost.

use crate::store::{self, MAIN, Text, Written};
use std::collections::HashSet;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The line a record starts with.
const HEAD: &str = "%YAML 2.0";

/// The fields of a clause, in the page's order (VIEWS.md 10), and `text`,
/// a clause kept whole.
const FIELDS: [&str; 7] = [
    "names", "takes", "context", "leaves", "body", "comment", "text",
];

/// Whether a source is a record: its first line is `%YAML 2.0`, with
/// nothing after it but a comment.
pub fn is_record(src: &str) -> bool {
    let first = src.split('\n').next().unwrap_or_default();
    match first.strip_prefix(HEAD) {
        Some(rest) => {
            let rest = rest.trim_end_matches('\r');
            rest.trim().is_empty()
                || rest.starts_with([' ', '\t']) && rest.trim_start().starts_with('#')
        }
        None => false,
    }
}

/// A source, March or a record, written in a style, `code` or `record`:
/// all of it, or only the words named, by their paths, in its order.
pub fn styled(src: &str, style: &str, words: &[String]) -> Result<String> {
    let mut items = outline_of(src)?;
    if !words.is_empty() {
        for w in words {
            if !items
                .iter()
                .any(|i| matches!(i, Written::Word { path, .. } if path == w))
            {
                return Err(format!("no word `{w}` is defined here").into());
            }
        }
        items.retain(|i| matches!(i, Written::Word { path, .. } if words.contains(path)));
    }
    Ok(match style {
        "record" => write(&items),
        _ => {
            let code = store::outlined(&items);
            store::outline(&code)?;
            code
        }
    })
}

/// What a source, March or a record, holds, in its order.
pub fn outline_of(src: &str) -> Result<Vec<Written>> {
    match is_record(src) {
        true => read(src),
        false => store::outline(src),
    }
}

/// A record as March, as `code` writes it.
pub fn to_code(src: &str) -> Result<String> {
    Ok(store::outlined(&read(src)?))
}

// ---------------------------------------------------------------- writing

/// An outline written as a record.
pub fn write(items: &[Written]) -> String {
    let mut out = format!("{HEAD}\n---\n");
    let flat: Vec<(Vec<&str>, &Written)> = items
        .iter()
        .map(|i| match i {
            Written::Word { path, .. } => (path.split('.').collect(), i),
            _ => (Vec::new(), i),
        })
        .collect();
    level(&flat, 0, &mut out);
    out
}

/// Items written at one level, `at` spaces in: a run of words of one
/// namespace as a mapping of its own, under the namespace's name, unless
/// that name is written at this level already, the namespace's words
/// coming back after others; then each by its path.
fn level(items: &[(Vec<&str>, &Written)], at: usize, out: &mut String) {
    let pad = " ".repeat(at);
    let mut used: HashSet<&str> = HashSet::new();
    let mut k = 0;
    while k < items.len() {
        let (parts, item) = &items[k];
        match item {
            Written::Break => out.push('\n'),
            Written::Note(n) => {
                for line in n.split('\n') {
                    out.push_str(&pad);
                    out.push('#');
                    if !line.is_empty() {
                        out.push(' ');
                        out.push_str(line);
                    }
                    out.push('\n');
                }
            }
            Written::Word { clauses, .. } if parts.len() == 1 => {
                used.insert(parts[0]);
                word(parts[0], clauses, at, out);
            }
            Written::Word { .. } => {
                let ns = parts[0];
                // The run: up to the last word of the namespace before a word
                // of another.
                let mut end = k + 1;
                let mut last = k;
                while end < items.len() {
                    match &items[end] {
                        (p, Written::Word { .. }) if p.len() > 1 && p[0] == ns => last = end,
                        (_, Written::Word { .. }) => break,
                        _ => {}
                    }
                    end += 1;
                }
                if used.insert(ns) {
                    out.push_str(&format!("{pad}{}:\n", key(ns)));
                    let inner: Vec<(Vec<&str>, &Written)> = items[k..=last]
                        .iter()
                        .map(|(p, i)| (p.get(1..).unwrap_or_default().to_vec(), *i))
                        .collect();
                    level(&inner, at + 2, out);
                } else {
                    for (p, i) in &items[k..=last] {
                        match i {
                            Written::Word { clauses, .. } => word(&p.join("."), clauses, at, out),
                            _ => level(&[(Vec::new(), *i)], at, out),
                        }
                    }
                }
                k = last + 1;
                continue;
            }
        }
        k += 1;
    }
}

/// A word: `import#: math.*` for an import or export list alone, else a
/// mapping of its fields, those all its clauses share, and its clauses.
fn word(name: &str, clauses: &[Text], at: usize, out: &mut String) {
    let pad = " ".repeat(at);
    let last = name.rsplit('.').next().unwrap_or(name);
    if matches!(last, "import#" | "export#")
        && let [c] = clauses
        && c.comment.is_empty()
        && let Some(list) = listed(&c.text)
    {
        out.push_str(&format!("{pad}{}: {list}\n", key(name)));
        return;
    }
    out.push_str(&format!("{pad}{}:\n", key(name)));
    let main = at == 0 && name == MAIN;
    let each: Vec<Vec<(&str, String)>> = clauses.iter().map(|c| fields(c, main)).collect();
    if let [one] = &each[..] {
        for (f, v) in one {
            field(f, v, at + 2, None, out);
        }
        return;
    }
    // What every clause says alike is said once, unless a clause would be
    // left saying nothing.
    let mut shared: Vec<&str> = FIELDS
        .iter()
        .copied()
        .filter(|f| {
            let first = each[0].iter().find(|(g, _)| g == f);
            first.is_some() && each.iter().all(|c| c.iter().find(|(g, _)| g == f) == first)
        })
        .collect();
    if each
        .iter()
        .any(|c| c.iter().all(|(f, _)| shared.contains(f)))
    {
        shared.retain(|f| *f != "body" && *f != "text");
    }
    for (f, v) in &each[0] {
        if shared.contains(f) {
            field(f, v, at + 2, None, out);
        }
    }
    out.push_str(&format!("{pad}  clauses:\n"));
    for c in &each {
        let mut first = true;
        for (f, v) in c.iter().filter(|(f, _)| !shared.contains(f)) {
            let dash = first.then_some(at + 4);
            field(f, v, at + 6, dash, out);
            first = false;
        }
    }
}

/// An import or export list, `: [| math.* |] ;`, as written inside its
/// brackets, if it is one line and needs no quotes.
fn listed(text: &str) -> Option<&str> {
    let list = text.strip_prefix(": [| ")?.strip_suffix(" |] ;")?;
    (plain(list) && !list.contains("|]") && !list.contains("[|")).then_some(list)
}

/// A field, `name: value`, `at` spaces in, or after a `- ` that is.
fn field(name: &str, value: &str, at: usize, dash: Option<usize>, out: &mut String) {
    match dash {
        Some(d) => out.push_str(&format!("{}- ", " ".repeat(d))),
        None => out.push_str(&" ".repeat(at)),
    }
    out.push_str(name);
    out.push(':');
    if value.is_empty() {
        out.push('\n');
    } else if plain(value) {
        out.push_str(&format!(" {value}\n"));
    } else if let Some(header) = block(value) {
        out.push_str(&format!(" {header}\n"));
        let text = value.strip_suffix('\n').unwrap_or(value);
        for line in text.split('\n') {
            if !line.is_empty() {
                out.push_str(&" ".repeat(at + 2));
                out.push_str(line);
            }
            out.push('\n');
        }
    } else {
        out.push_str(&format!(" {}\n", quoted(value)));
    }
}

/// A key: plain if it can be, else in double quotes.
fn key(k: &str) -> String {
    let marker = k.starts_with("---") || k.starts_with("...");
    match plain(k) && k != "<<" && !k.starts_with('%') && !marker {
        true => k.to_string(),
        false => quoted(k),
    }
}

/// Whether text may be written as a plain scalar (YAML 2.0, 6.1): one line,
/// no space at either end, not starting with an indicator, and no `: ` or
/// ` #` in it.
fn plain(v: &str) -> bool {
    let Some(first) = v.chars().next() else {
        return false;
    };
    let second = v.chars().nth(1);
    let spaced = |c: Option<char>| c.is_none_or(|c| c == ' ' || c == '\t');
    let bad_start = ",[]{}#&*!|>'\"".contains(first) || "-?:".contains(first) && spaced(second);
    let bad_ends = v.starts_with([' ', '\t']) || v.ends_with([' ', '\t', ':']);
    let breaks = [": ", ":\t", " #", "\t#"].iter().any(|s| v.contains(s));
    !(v.contains('\n') || !printable(v) || bad_start || bad_ends || breaks)
}

/// Whether every character may stand outside double quotes (YAML 2.0, 3).
fn printable(v: &str) -> bool {
    v.chars().all(|c| {
        matches!(c, '\t' | '\u{20}'..='\u{7e}' | '\u{a0}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
            && !matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}')
    })
}

/// The header of a literal block scalar that holds text exactly, `|-`, or
/// `|` for text ending in one line break, if one can: its first line of
/// text not starting with a space, any blank lines before it empty, its
/// last line not blank.
fn block(v: &str) -> Option<&'static str> {
    let (text, header) = match v.strip_suffix('\n') {
        Some(t) => (t, "|"),
        None => (v, "|-"),
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let first = lines.iter().position(|l| !l.trim().is_empty())?;
    let ok = lines.iter().all(|l| printable(l))
        && lines[..first].iter().all(|l| l.is_empty())
        && !lines[first].starts_with([' ', '\t'])
        && !lines.last().is_some_and(|l| l.trim().is_empty());
    ok.then_some(header)
}

/// Text in double quotes, with JSON's escapes.
fn quoted(v: &str) -> String {
    let mut out = String::from("\"");
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ---------------------------------------------------------------- a clause

/// A clause as fields: `main`'s whole text is its body; another's text is
/// read as `: < names | takes [ context ] ? >. body < leaves >. ;`, as
/// much of that as it has, and kept whole, `text`, if the fields would not
/// give it back exactly as written.
fn fields(c: &Text, main: bool) -> Vec<(&'static str, String)> {
    let mut out = match main {
        true => vec![("body", c.text.clone())],
        false => [(true, true), (true, false), (false, true), (false, false)]
            .into_iter()
            .find_map(|(context, leaves)| {
                let p = split(&c.text, context, leaves)?;
                (assemble(&p) == c.text).then(|| p.fields())
            })
            .unwrap_or_else(|| vec![("text", c.text.clone())]),
    };
    if !c.comment.is_empty() {
        out.push(("comment", c.comment.clone()));
    }
    out
}

/// A clause's parts, its body as the record writes it: each line after the
/// first without the two spaces March indents it by, and an empty first
/// line where the body starts on the line after the signature's.
#[derive(Debug, Default, PartialEq)]
struct Parts {
    names: Option<String>,
    takes: Option<String>,
    context: Option<String>,
    leaves: Option<String>,
    body: String,
}

impl Parts {
    fn fields(self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        let some = [
            ("names", self.names),
            ("takes", self.takes),
            ("context", self.context),
            ("leaves", self.leaves),
        ];
        for (f, v) in some {
            if let Some(v) = v {
                out.push((f, v));
            }
        }
        out.push(("body", self.body));
        out
    }
}

/// A clause's text, `: … ;`, from its parts.
fn assemble(p: &Parts) -> String {
    let mut t = String::from(":");
    if let Some(takes) = &p.takes {
        let mut sig = vec!["<"];
        if let Some(n) = &p.names {
            sig.extend([n.as_str(), "|"]);
        }
        sig.push(takes);
        if let Some(c) = &p.context {
            sig.extend(["[", c.as_str(), "]", "?"]);
        }
        sig.push(">.");
        sig.retain(|w| !w.is_empty());
        t.push(' ');
        t.push_str(&sig.join(" "));
    }
    let mut body = indented(&p.body);
    if let Some(l) = &p.leaves {
        let check = format!("< {l} >.");
        body = match body.is_empty() {
            true => check,
            false => format!("{body} {check}"),
        };
    }
    match () {
        _ if body.is_empty() => t.push(' '),
        _ if body.starts_with('\n') => t.push_str(&body),
        _ => {
            t.push(' ');
            t.push_str(&body);
        }
    }
    if !body.is_empty() {
        t.push(' ');
    }
    t.push(';');
    t
}

/// A body as March indents it: each line after the first two spaces in.
fn indented(body: &str) -> String {
    let mut lines = body.split('\n');
    let mut out = lines.next().unwrap_or_default().to_string();
    for l in lines {
        out.push('\n');
        if !l.is_empty() {
            out.push_str("  ");
            out.push_str(l);
        }
    }
    out
}

/// A clause's text read as parts, the guard taken out of the signature as
/// its context and the body's last check as what it leaves where asked;
/// none if it is not written `: … ;`, or a comment follows its `;`.
fn split(text: &str, context: bool, leaves: bool) -> Option<Parts> {
    if !text.strip_prefix(':')?.starts_with([' ', '\n']) {
        return None;
    }
    let toks = scan(text)?;
    let words: Vec<&str> = toks.iter().map(|&(a, b)| &text[a..b]).collect();
    if words.first() != Some(&":") || words.last() != Some(&";") {
        return None;
    }
    let n = toks.len() - 1;
    let mut p = Parts::default();
    // The signature, `< … >.`, first.
    let mut from = 1;
    if words.get(1) == Some(&"<")
        && let Some(close) = closing(&words, 1).filter(|&c| c < n && words[c] == ">.")
    {
        let (iw, it) = (&words[2..close], &toks[2..close]);
        let span = |a: usize, b: usize| match a < b {
            true => text[it[a].0..it[b - 1].1].to_string(),
            false => String::new(),
        };
        let mut start = 0;
        if let Some(b) = top_level(iw, |w| w == "|") {
            p.names = Some(span(0, b));
            start = b + 1;
        }
        let mut end = iw.len();
        if context
            && end >= start + 3
            && iw[end - 1] == "?"
            && iw[end - 2] == "]"
            && let Some(open) =
                (start..end - 2).find(|&k| iw[k] == "[" && closing(iw, k) == Some(end - 2))
        {
            p.context = Some(span(open + 1, end - 2));
            end = open;
        }
        p.takes = Some(span(start, end));
        from = close + 1;
    }
    let begin = toks[from - 1].1;
    let mut stop = toks[n].0;
    // What it leaves: a last check on the body's last line.
    if leaves && n > from && words[n - 1] == ">." {
        let bw = &words[from..n];
        if let Some(open) =
            (0..bw.len()).find(|&k| bw[k] == "<" && closing(bw, k) == Some(bw.len() - 1))
        {
            let (lt, gt) = (toks[from + open], toks[n - 1]);
            let inner = text[lt.1..gt.0].trim();
            if !text[lt.0..gt.1].contains('\n')
                && !inner.is_empty()
                && &text[gt.1..toks[n].0] == " "
            {
                p.leaves = Some(inner.to_string());
                stop = lt.0;
            }
        }
    }
    let region = &text[begin..stop];
    let body = match region {
        " " => String::new(),
        r => {
            let r = r.strip_suffix(' ')?;
            if r.ends_with([' ', '\t', '\n']) {
                return None;
            }
            match r.strip_prefix(' ') {
                Some(b) => b.to_string(),
                None if r.starts_with('\n') => r.to_string(),
                None => return None,
            }
        }
    };
    p.body = outdented(&body)?;
    Some(p)
}

/// A body as the record writes it: each line after the first without the
/// two spaces March indents it by; none if a line is indented less.
fn outdented(body: &str) -> Option<String> {
    let mut lines = body.split('\n');
    let mut out = lines.next().unwrap_or_default().to_string();
    for l in lines {
        out.push('\n');
        if !l.is_empty() {
            out.push_str(l.strip_prefix("  ")?);
        }
    }
    Some(out)
}

/// The words of a clause's text, by where each starts and ends: a string
/// one with its holes, a quoted symbol one, a comment one to its line's
/// end; none where a block comment is.
fn scan(text: &str) -> Option<Vec<(usize, usize)>> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        let end = text[i..]
            .find(|c: char| c.is_ascii_whitespace())
            .map_or(b.len(), |n| i + n);
        let word = &text[i..end];
        if word.starts_with("---") {
            return None;
        }
        if word.starts_with("--") {
            i = text[i..].find('\n').map_or(b.len(), |n| i + n);
        } else if b[i] == b'"' {
            i = string_end(text, i)?;
            // The rest of the word, `"…"!` or the like.
            i = text[i..]
                .find(|c: char| c.is_ascii_whitespace())
                .map_or(b.len(), |n| i + n);
        } else if b[i] == b'\'' && word.len() > 1 {
            let mut j = i + 1;
            loop {
                let n = text[j..].find('\'')?;
                if b.get(j + n + 1) == Some(&b'\'') {
                    j += n + 2;
                } else {
                    i = j + n + 1;
                    break;
                }
            }
            i = text[i..]
                .find(|c: char| c.is_ascii_whitespace())
                .map_or(b.len(), |n| i + n);
        } else {
            i = end;
        }
        out.push((start, i));
    }
    Some(out)
}

/// The byte after the string whose quote is at `i`: an escape is a
/// backslash and the character after it, and a hole, `\[ … ]`, holds code.
fn string_end(text: &str, mut i: usize) -> Option<usize> {
    let b = text.as_bytes();
    i += 1;
    while i < b.len() {
        match b[i] {
            b'"' => return Some(i + 1),
            b'\\' if b.get(i + 1) == Some(&b'[') => {
                i = hole_end(text, i + 2)?;
            }
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    None
}

/// The byte after the `]` closing a hole whose code starts at `i`.
fn hole_end(text: &str, mut i: usize) -> Option<usize> {
    let b = text.as_bytes();
    let mut depth = 0usize;
    while i < b.len() {
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i] == b'"' {
            i = string_end(text, i)?;
            continue;
        }
        let end = text[i..]
            .find(|c: char| c.is_ascii_whitespace())
            .map_or(b.len(), |n| i + n);
        match &text[i..end] {
            w if w.starts_with(']') && depth == 0 => return Some(i + 1),
            "[" => depth += 1,
            "]" => depth -= 1,
            _ => {}
        }
        i = end;
    }
    None
}

/// Whether a word opens a bracket, or closes one, a `.` after it applying.
fn opens(w: &str) -> bool {
    matches!(w, "[" | "(" | "{" | "<" | "[|")
}

fn closes(w: &str) -> bool {
    matches!(
        w.strip_suffix('.').unwrap_or(w),
        "]" | ")" | "}" | ">" | "|]"
    )
}

/// The word closing the bracket opened at `open`.
fn closing(ws: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (k, w) in ws.iter().enumerate().skip(open) {
        if opens(w) {
            depth += 1;
        } else if closes(w) {
            depth -= 1;
            if depth == 0 {
                return Some(k);
            }
        }
    }
    None
}

/// The first word outside any bracket that is what is looked for.
fn top_level(ws: &[&str], is: impl Fn(&str) -> bool) -> Option<usize> {
    let mut depth = 0i32;
    for (k, w) in ws.iter().enumerate() {
        if opens(w) {
            depth += 1;
        } else if closes(w) {
            depth -= 1;
        } else if depth == 0 && is(w) {
            return Some(k);
        }
    }
    None
}

// ---------------------------------------------------------------- reading

/// A node of the record: text, a mapping in order with its comments and
/// blank lines, or a sequence.
#[derive(Debug)]
enum Node {
    Text(String),
    Map(Vec<Pair>),
    Seq(Vec<Node>),
}

#[derive(Debug)]
enum Pair {
    /// A key, its value, and the line it is on.
    Of(String, Node, usize),
    Note(String),
    Break,
}

/// A record read as an outline.
pub fn read(src: &str) -> Result<Vec<Written>> {
    if !is_record(src) {
        return Err("a record starts with the line `%YAML 2.0`".into());
    }
    let lines = src
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
        .collect();
    let mut r = Lines { lines, i: 1 };
    while r.i < r.lines.len() && blank(&r.lines[r.i]) {
        r.i += 1;
    }
    match r.lines.get(r.i).map(|l| l.trim_end()) {
        Some("---") => r.i += 1,
        Some(l) if l.starts_with("---") => {
            return Err(r.err("a record's document starts `---` alone: not named, not a table"));
        }
        _ => return Err(r.err("after `%YAML 2.0`, a record's line is `---`")),
    }
    let root = r.map(0)?;
    if r.i < r.lines.len() {
        return Err(r.err("a record is one mapping, of its words, and nothing after it"));
    }
    let mut out = Vec::new();
    walk(&root, "", &mut out, &mut HashSet::new())?;
    Ok(out)
}

struct Lines {
    lines: Vec<String>,
    i: usize,
}

/// The spaces a line starts with.
fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn blank(line: &str) -> bool {
    line.trim_matches(' ').is_empty()
}

fn note(line: &str) -> bool {
    line.trim_start_matches(' ').starts_with('#')
}

/// Whether a line starts an item of a sequence.
fn dashed(body: &str) -> bool {
    body.starts_with("- ") || body == "-"
}

impl Lines {
    fn err(&self, msg: &str) -> Box<dyn std::error::Error> {
        format!("record line {}: {msg}", self.i + 1).into()
    }

    /// Whether the blank lines and comments at `i` come before more of a
    /// node `at` spaces in: the next line that is neither is indented that
    /// far, or there is none and the node is the root.
    fn inside(&self, mut i: usize, at: usize) -> bool {
        while i < self.lines.len() && (blank(&self.lines[i]) || note(&self.lines[i])) {
            i += 1;
        }
        match self.lines.get(i) {
            Some(l) => indent(l) >= at,
            None => at == 0,
        }
    }

    /// A block mapping at `at` spaces, with its comments and blank lines.
    fn map(&mut self, at: usize) -> Result<Vec<Pair>> {
        let mut pairs: Vec<Pair> = Vec::new();
        let mut keys = HashSet::new();
        while self.i < self.lines.len() {
            let line = self.lines[self.i].clone();
            let lead = &line[..line.len() - line.trim_start().len()];
            if lead.contains('\t') {
                return Err(self.err("indentation is spaces, not tabs"));
            }
            if blank(&line) || note(&line) {
                if !self.inside(self.i, at) {
                    break;
                }
                if blank(&line) {
                    if !matches!(pairs.last(), Some(Pair::Break) | None) {
                        pairs.push(Pair::Break);
                    }
                } else {
                    let t = &line.trim_start_matches(' ')[1..];
                    let t = t.strip_prefix(' ').unwrap_or(t).to_string();
                    match pairs.last_mut() {
                        Some(Pair::Note(n)) => {
                            n.push('\n');
                            n.push_str(&t);
                        }
                        _ => pairs.push(Pair::Note(t)),
                    }
                }
                self.i += 1;
                continue;
            }
            let n = indent(&line);
            if n < at {
                break;
            }
            if n > at {
                return Err(self.err("a line indented more than the mapping it is in"));
            }
            let body = &line[n..];
            if dashed(body) {
                return Err(self.err("a sequence where a key was looked for"));
            }
            if body.starts_with("...") || body.starts_with("---") {
                return Err(self.err("a record is one document"));
            }
            let (k, rest) = self.key(body)?;
            if !keys.insert(k.clone()) {
                return Err(self.err(&format!("`{k}` is written twice")));
            }
            let line_no = self.i + 1;
            self.i += 1;
            let value = self.value(&rest, at)?;
            pairs.push(Pair::Of(k, value, line_no));
        }
        while matches!(pairs.last(), Some(Pair::Break)) {
            pairs.pop();
        }
        Ok(pairs)
    }

    /// A key, and the rest of its line after its `:`.
    fn key(&self, body: &str) -> Result<(String, String)> {
        if body.starts_with('"') {
            let (k, end) = self.double(body)?;
            let rest = body[end..].trim_start_matches(' ');
            let rest = rest
                .strip_prefix(':')
                .ok_or_else(|| self.err("a key in quotes is followed by `:`"))?;
            if !(rest.is_empty() || rest.starts_with(' ')) {
                return Err(self.err("a key's `:` is followed by a space or the line's end"));
            }
            return Ok((k, rest.to_string()));
        }
        if body.starts_with('\'') {
            return Err(
                self.err("single quotes are not read: write a key plain or in double quotes")
            );
        }
        let colon = body
            .match_indices(':')
            .map(|(k, _)| k)
            .find(|&k| matches!(body.as_bytes().get(k + 1), None | Some(b' ')))
            .ok_or_else(|| self.err("a line of a mapping is `key: value`"))?;
        let k = body[..colon].trim_end();
        if !plain(k) || k == "<<" {
            return Err(self.err(&format!(
                "`{k}` cannot be a plain key: write it in double quotes"
            )));
        }
        Ok((k.to_string(), body[colon + 1..].to_string()))
    }

    /// A value: on its key's line, or on the lines below it.
    fn value(&mut self, rest: &str, at: usize) -> Result<Node> {
        let v = rest.trim_start_matches(' ');
        let v = match v.find(" #") {
            Some(k) if !v.starts_with('"') => &v[..k],
            _ => v,
        }
        .trim_end();
        if v.is_empty() || v.starts_with('#') {
            // Below it: a mapping, a sequence, or nothing.
            let mut next = self.i;
            while next < self.lines.len() && (blank(&self.lines[next]) || note(&self.lines[next])) {
                next += 1;
            }
            let Some(line) = self.lines.get(next) else {
                return Ok(Node::Text(String::new()));
            };
            let n = indent(line);
            if dashed(&line[n..]) && n >= at {
                return Ok(Node::Seq(self.seq(n)?));
            }
            if n > at {
                return Ok(Node::Map(self.map(n)?));
            }
            return Ok(Node::Text(String::new()));
        }
        match v {
            "|" | "|-" => return Ok(Node::Text(self.block(at, v == "|"))),
            _ if v.starts_with(['|', '>']) => {
                return Err(self.err("of block scalars only `|` and `|-` are read"));
            }
            _ => {}
        }
        if v.starts_with('"') {
            let (t, end) = self.double(v)?;
            let after = v[end..].trim();
            if !after.is_empty() && !after.starts_with('#') {
                return Err(self.err("text after a quoted value"));
            }
            return Ok(Node::Text(t));
        }
        if v.starts_with(['[', '{']) {
            return Err(
                self.err("flow collections are not read: write the value as a block scalar, `|-`")
            );
        }
        if v.starts_with('\'') {
            return Err(self.err(
                "single quotes are not read: write the value plain, in double quotes, or as a block scalar",
            ));
        }
        if v.starts_with(['&', '*', '!']) {
            return Err(self.err("anchors, references and tags are not read"));
        }
        if !plain(v) {
            return Err(self.err(&format!(
                "`{v}` cannot be plain: write it as a block scalar, `|-`"
            )));
        }
        Ok(Node::Text(v.to_string()))
    }

    /// A double-quoted scalar at the start of `s`, and the byte after it.
    fn double(&self, s: &str) -> Result<(String, usize)> {
        let mut out = String::new();
        let mut chars = s.char_indices().skip(1);
        while let Some((k, c)) = chars.next() {
            match c {
                '"' => return Ok((out, k + 1)),
                '\\' => {
                    let (_, e) = chars
                        .next()
                        .ok_or_else(|| self.err("a quoted value ends inside an escape"))?;
                    match e {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let hex: String =
                                (0..4).filter_map(|_| chars.next().map(|c| c.1)).collect();
                            let n = u32::from_str_radix(&hex, 16)
                                .map_err(|_| self.err("`\\u` takes four hex digits"))?;
                            let c = char::from_u32(n)
                                .ok_or_else(|| self.err("an escape that is no character"))?;
                            out.push(c);
                        }
                        _ => return Err(self.err(&format!("no escape `\\{e}` in double quotes"))),
                    }
                }
                c => out.push(c),
            }
        }
        Err(self.err("a quoted value is one line, ending with `\"`"))
    }

    /// A literal block scalar below a key `at` spaces in: its lines less the
    /// indent its first sets, blank lines inside it kept and those after it
    /// not, and a line break at its end for `|`.
    fn block(&mut self, at: usize, newline: bool) -> String {
        let start = self.i;
        let first = self.lines[start..]
            .iter()
            .find(|l| !blank(l))
            .map(|l| indent(l));
        let Some(m) = first.filter(|&m| m > at) else {
            return String::new();
        };
        let mut text: Vec<String> = Vec::new();
        let mut end = start;
        for (k, l) in self.lines.iter().enumerate().skip(start) {
            if blank(l) {
                text.push(l.get(m..).unwrap_or_default().to_string());
            } else if indent(l) >= m {
                text.push(l[m..].to_string());
                end = k + 1;
            } else {
                break;
            }
        }
        text.truncate(end - start);
        self.i = end;
        let mut t = text.join("\n");
        if newline && !t.is_empty() {
            t.push('\n');
        }
        t
    }

    /// A block sequence of mappings at `at` spaces, each item's first pair
    /// on its `- ` line.
    fn seq(&mut self, at: usize) -> Result<Vec<Node>> {
        let mut items = Vec::new();
        while self.i < self.lines.len() {
            let line = self.lines[self.i].clone();
            if blank(&line) || note(&line) {
                if !self.inside(self.i, at) {
                    break;
                }
                if note(&line) {
                    return Err(self.err(
                        "a comment inside a word is not kept: say it in its `comment:` field",
                    ));
                }
                self.i += 1;
                continue;
            }
            let n = indent(&line);
            if n < at {
                break;
            }
            let body = &line[n..];
            if n > at || !dashed(body) {
                return Err(self.err("an item of a sequence starts `- ` where the others do"));
            }
            if body.trim_end() == "-" {
                return Err(
                    self.err("a clause is a mapping, its fields on the `- ` line and below")
                );
            }
            // The item's first pair on the dash's line, the rest under it.
            let after = &body[2..];
            let inner = n + 2 + indent(after);
            self.lines[self.i] = format!("{}{}", " ".repeat(inner), after.trim_start_matches(' '));
            items.push(Node::Map(self.map(inner)?));
        }
        Ok(items)
    }
}

/// A mapping of words read in order: a word, a namespace of words, a
/// comment, a blank line, a namespace's words by their paths.
fn walk(
    pairs: &[Pair],
    ns: &str,
    out: &mut Vec<Written>,
    seen: &mut HashSet<String>,
) -> Result<()> {
    for p in pairs {
        let (k, node, line) = match p {
            Pair::Note(n) => {
                out.push(Written::Note(n.clone()));
                continue;
            }
            Pair::Break => {
                if !matches!(out.last(), Some(Written::Break) | None) {
                    out.push(Written::Break);
                }
                continue;
            }
            Pair::Of(k, node, line) => (k, node, *line),
        };
        let path = format!("{ns}{k}");
        let at = |msg: String| -> Box<dyn std::error::Error> {
            format!("record line {line}: {msg}").into()
        };
        let clauses = match node {
            Node::Text(v) => {
                let last = k.rsplit('.').next().unwrap_or(k);
                if !matches!(last, "import#" | "export#") {
                    return Err(at(format!(
                        "`{k}` is a word, its value its fields, `body:` and the rest, or a namespace of words"
                    )));
                }
                if v.is_empty() {
                    return Err(at(format!("`{k}` lists nothing: write `{k}: math.*`")));
                }
                vec![Text {
                    comment: String::new(),
                    text: format!(": [| {v} |] ;"),
                }]
            }
            Node::Map(m) if is_word(m) => {
                let main = ns.is_empty() && k == MAIN;
                clauses(m, main).map_err(|e| at(format!("`{path}`: {e}")))?
            }
            Node::Map(m) => {
                walk(m, &format!("{path}."), out, seen)?;
                continue;
            }
            Node::Seq(_) => {
                return Err(at(format!(
                    "`{k}` is a word or a namespace, not a sequence"
                )));
            }
        };
        if !seen.insert(path.clone()) {
            return Err(at(format!("`{path}` is written twice")));
        }
        out.push(Written::Word { path, clauses });
    }
    Ok(())
}

/// Whether a mapping is a word's: it has a body, its clauses or its text.
fn is_word(m: &[Pair]) -> bool {
    m.iter().any(
        |p| matches!(p, Pair::Of(k, _, _) if matches!(k.as_str(), "body" | "clauses" | "text")),
    )
}

/// A field's name and text, from a pair of a word's mapping or a clause's.
fn text_field(p: &Pair) -> Result<Option<(&str, &str)>> {
    match p {
        Pair::Break => Ok(None),
        Pair::Note(_) => {
            Err("a comment inside a word is not kept: say it in its `comment:` field".into())
        }
        Pair::Of(k, _, _) if !FIELDS.contains(&k.as_str()) => Err(format!(
            "no field `{k}`: a clause's are {}, and a word's `clauses` too",
            FIELDS.join(", ")
        )
        .into()),
        Pair::Of(k, Node::Text(v), _) => Ok(Some((k.as_str(), v.as_str()))),
        Pair::Of(k, _, _) => Err(format!("`{k}` is text").into()),
    }
}

/// A word's clauses from its fields: those it gives every clause, and each
/// clause's own.
fn clauses(m: &[Pair], main: bool) -> Result<Vec<Text>> {
    let mut shared: Vec<(&str, &str)> = Vec::new();
    let mut each: Option<&Vec<Node>> = None;
    for p in m {
        match p {
            Pair::Of(k, Node::Seq(items), _) if k == "clauses" => each = Some(items),
            Pair::Of(k, _, _) if k == "clauses" => {
                return Err("`clauses:` is a sequence, each `- ` a clause".into());
            }
            p => shared.extend(text_field(p)?),
        }
    }
    let mut lists: Vec<Vec<(&str, &str)>> = Vec::new();
    match each {
        None => lists.push(Vec::new()),
        Some(items) => {
            for item in items {
                let Node::Map(pairs) = item else {
                    return Err("a clause is a mapping".into());
                };
                let mut own = Vec::new();
                for p in pairs {
                    if let Some((k, v)) = text_field(p)? {
                        if shared.iter().any(|(f, _)| *f == k) {
                            return Err(
                                format!("`{k}` is said for every clause and for one").into()
                            );
                        }
                        own.push((k, v));
                    }
                }
                lists.push(own);
            }
        }
    }
    if main && lists.len() != 1 {
        return Err("`main`, the code outside the clauses, is one clause".into());
    }
    lists
        .into_iter()
        .map(|own| {
            let all: Vec<(&str, &str)> = shared.iter().copied().chain(own).collect();
            let get = |f: &str| {
                all.iter()
                    .find(|(g, _)| *g == f)
                    .map(|(_, v)| v.to_string())
            };
            let other = |allowed: &[&str]| {
                all.iter()
                    .find(|(f, _)| !allowed.contains(f))
                    .map(|(f, _)| *f)
            };
            let comment = get("comment").unwrap_or_default();
            if main {
                if let Some(f) = other(&["body", "comment"]) {
                    return Err(format!("`main` has a body and a comment, not `{f}`").into());
                }
                return Ok(Text {
                    comment,
                    text: get("body").unwrap_or_default(),
                });
            }
            if let Some(t) = get("text") {
                if let Some(f) = other(&["text", "comment"]) {
                    return Err(format!("a clause kept whole, `text`, has no `{f}`").into());
                }
                if !t.starts_with(':') {
                    return Err("a clause's `text` starts with its `:`".into());
                }
                return Ok(Text { comment, text: t });
            }
            if get("takes").is_none()
                && let Some(f) = ["names", "context"].into_iter().find(|f| get(f).is_some())
            {
                return Err(format!("`{f}` is part of the signature, which `takes` gives").into());
            }
            let body = get("body").ok_or("a clause has a `body`, empty if it does nothing")?;
            let p = Parts {
                names: get("names"),
                takes: get("takes"),
                context: get("context"),
                leaves: get("leaves"),
                body,
            };
            Ok(Text {
                comment,
                text: assemble(&p),
            })
        })
        .collect()
}
