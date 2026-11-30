//! Values written by their types, as March reads them back.

use crate::error::Pos;
use crate::machine::Machine;
use crate::prims::show_dec;
use crate::read::{Tok, read};
use crate::stage::View;
use crate::symbols::Symbols;
use crate::types::{Base, SYMBOL, Term, Type, Types};

/// Elements shown of a collection, before the count of the rest.
const SHOWN: usize = 16;

pub fn value(m: &Machine, types: &Types, v: u64, t: Type, out: &mut String) {
    match types.term(t) {
        Term::Base(Base::I64) => out.push_str(&(v as i64).to_string()),
        Term::Base(Base::F64) => out.push_str(&format!("{:?}", f64::from_bits(v))),
        Term::Base(Base::Money) => out.push_str(&show_dec((v as i64).into(), 2)),
        Term::Base(Base::Nil) => out.push_str("nil"),
        Term::Base(Base::Bool) => out.push_str(if v == 0 { "false" } else { "true" }),
        // A union's value, by the type its tag names.
        Term::Or(..) => match m.sequence(v) {
            Ok(seq) if seq.len() == 2 => {
                let mut cells = seq.iter();
                let (&tag, &x) = (cells.next().expect("two"), cells.next().expect("two"));
                value(m, types, x, tag as Type, out)
            }
            _ => out.push_str(&format!("<union {v}>")),
        },
        Term::Base(Base::String) => match m.text(v).ok().and_then(|t| t.to_text()) {
            Some(s) => quoted(&s, out),
            None => out.push_str(&format!("<string {v}>")),
        },
        // A symbol by its name, as it is spelled: `Locked`, `x'`.
        Term::Base(Base::Symbol) => match m.text(v).ok().and_then(|t| t.to_text()) {
            Some(s) => symbol(&s, out),
            None => out.push_str(&format!("<sym {v}>")),
        },
        Term::Ary(e) | Term::Vec(_, e) => {
            let Ok(seq) = m.sequence(v) else {
                out.push_str(&format!("<array {v}>"));
                return;
            };
            out.push('(');
            for &x in seq.iter().take(SHOWN) {
                out.push(' ');
                value(m, types, x, e, out);
            }
            if seq.len() > SHOWN {
                out.push_str(&format!(" … {} more", seq.len() - SHOWN));
            }
            out.push_str(" )");
        }
        Term::Tuple(_) => {
            let es = types.elements(t).expect("a tuple").to_vec();
            let Ok(seq) = m.sequence(v) else {
                out.push_str(&format!("<tuple {v}>"));
                return;
            };
            out.push('(');
            for (&x, e) in seq.iter().zip(es) {
                out.push(' ');
                value(m, types, x, e, out);
            }
            out.push_str(" )");
        }
        // A type of its own shows as its representation does, and a type with
        // properties as the type.
        Term::Own(_, r) | Term::Has(r, _) => value(m, types, v, r, out),
        // A union of values is a symbol.
        Term::Among(_) => value(m, types, v, SYMBOL, out),
        // A record shows as a map does, its keys symbols (TYPES.md 2.11).
        Term::Record(_) | Term::RecordLit(_) => {
            let fs = types.fields(t).expect("a record");
            let Ok(seq) = m.sequence(v) else {
                out.push_str(&format!("<record {v}>"));
                return;
            };
            out.push('{');
            for (&x, (k, e)) in seq.iter().zip(fs.iter()) {
                out.push(' ');
                symbol(k, out);
                out.push(' ');
                value(m, types, x, *e, out);
            }
            out.push_str(" }");
        }
        Term::Map(k, val) => {
            let Ok(map) = m.map(v) else {
                out.push_str(&format!("<map {v}>"));
                return;
            };
            let mut entries: Vec<(String, u64, u64)> = map
                .iter()
                .map(|(&key, &x)| {
                    let mut s = String::new();
                    value(m, types, key, k, &mut s);
                    (s, key, x)
                })
                .collect();
            // By key, as `sort` orders: numbers by value, strings by text.
            match types.term(k) {
                Term::Base(Base::I64 | Base::Money) => entries.sort_by_key(|e| e.1 as i64),
                Term::Base(Base::F64) => {
                    entries.sort_by(|x, y| f64::from_bits(x.1).total_cmp(&f64::from_bits(y.1)))
                }
                Term::Base(Base::String) => {
                    entries.sort_by_cached_key(|e| m.text(e.1).ok().and_then(|t| t.to_text()))
                }
                _ => entries.sort(),
            }
            out.push('{');
            for (key, _, x) in entries.iter().take(SHOWN) {
                out.push(' ');
                out.push_str(key);
                out.push(' ');
                value(m, types, *x, val, out);
            }
            if entries.len() > SHOWN {
                out.push_str(&format!(" … {} more", entries.len() - SHOWN));
            }
            out.push_str(" }");
        }
        _ => out.push_str(&(v as i64).to_string()),
    }
}

/// A symbol as March reads it back: a name with a prime, `x'`, `Snake'`,
/// and text that is no name quoted, `'two words'`.
pub fn symbol(s: &str, out: &mut String) {
    let reads = |spelled: &str| {
        let none = Symbols::parse("").expect("an empty table");
        matches!(read(spelled, &none).as_deref(), Ok([t]) if t.tok == Tok::Name(s.into()))
    };
    if !s.contains('\'') && reads(&format!("{s}'")) {
        out.push_str(s);
        out.push('\'');
    } else {
        crate::read::quote(s, out);
    }
}

/// A string as a literal: escapes for `\`, `"` and control characters.
pub fn quoted(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n;"),
            '\t' => out.push_str("\\t;"),
            '\r' => out.push_str("\\r;"),
            c if c.is_control() => out.push_str(&format!("\\#{};", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Steps written wider than this have their stack after them, unaligned.
const STEP_WIDTH: usize = 32;

/// Clauses as the stack view shows them (doc/design/VIEWS.md 4): each step
/// of a body as written in `src`, beside the types on the stack after it,
/// in a signature's brackets, so they read back as March. A clause checked
/// only where it is applied is shown whole, and says so.
pub fn views(views: &[View], src: &str, types: &Types) -> String {
    let lines: Vec<Vec<char>> = src.split('\n').map(|l| l.chars().collect()).collect();
    let mut out = String::new();
    for v in views {
        let Some(steps) = &v.steps else {
            let whole = between(&lines, v.at, v.end);
            out.push_str(&format!("{whole} ;  -- checked where applied\n"));
            continue;
        };
        // A step written as several tokens, `dup`'s `dup .`, is one, and so
        // is a string or a bracket, `"ab"`'s `[ … ] str# !`: a step ends
        // where its text is whole.
        let mut shown: Vec<(Pos, Vec<Type>)> = Vec::new();
        let mut whole = true;
        for (k, s) in steps.iter().enumerate() {
            match shown.last_mut() {
                Some(last) if steps[k - 1].0 == s.0 || !whole => last.1.clone_from(&s.1),
                _ => shown.push(s.clone()),
            }
            let to = steps[k + 1..]
                .iter()
                .find(|n| n.0 != s.0)
                .map_or(v.end, |n| n.0);
            whole = k == 0 || balanced(&between(&lines, shown.last().expect("one").0, to));
        }
        // Where the check failed or stopped, the step there or else the last.
        let marked = |p: Option<Pos>| {
            p.map(|p| {
                shown
                    .iter()
                    .position(|s| s.0 == p)
                    .unwrap_or(shown.len() - 1)
            })
        };
        let (fails, stops) = (marked(v.fails), marked(v.stops));
        let rows: Vec<(String, String)> = shown
            .iter()
            .enumerate()
            .map(|(k, (at, tys))| {
                let to = shown.get(k + 1).map_or(v.end, |s| s.0);
                let indent = if k == 0 { "" } else { "  " };
                let stack = match () {
                    _ if fails == Some(k) => "-- fails here".to_string(),
                    _ if stops == Some(k) => "-- from here checked where applied".to_string(),
                    _ => check_text(tys, types),
                };
                (format!("{indent}{}", between(&lines, *at, to)), stack)
            })
            .collect();
        let width = rows
            .iter()
            .map(|r| r.0.chars().count())
            .filter(|&w| w <= STEP_WIDTH)
            .max()
            .unwrap_or(0);
        for (step, stack) in rows {
            let pad = width.saturating_sub(step.chars().count());
            out.push_str(&format!("{step}{}  {stack}\n", " ".repeat(pad)));
        }
        out.push_str(";\n");
    }
    out
}

/// Whether text holds whole strings and brackets, each closed that opens.
fn balanced(text: &str) -> bool {
    let mut outside = String::new();
    let (mut quoted, mut escaped) = (false, false);
    for c in text.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ if !quoted => outside.push(c),
            _ => {}
        }
    }
    let mut depth = 0i32;
    for w in outside.split_whitespace() {
        depth += i32::from(opens(w)) - i32::from(closes(w));
    }
    !quoted && depth == 0
}

/// Whether a word opens a bracket; brackets are words of their own.
fn opens(w: &str) -> bool {
    matches!(w, "[" | "(" | "{" | "<")
}

/// Whether a word closes one, `]`, `>.` or `]?`.
fn closes(w: &str) -> bool {
    matches!(w.as_bytes().first(), Some(b']' | b')' | b'}' | b'>'))
}

/// The source from one place to another, on one line, without comments.
fn between(lines: &[Vec<char>], from: Pos, to: Pos) -> String {
    let mut words = Vec::new();
    for l in from.line..=to.line {
        let Some(line) = lines.get(l as usize - 1) else {
            break;
        };
        let start = if l == from.line {
            from.col as usize - 1
        } else {
            0
        };
        let end = if l == to.line {
            (to.col as usize - 1).min(line.len())
        } else {
            line.len()
        };
        let text: String = line.get(start..end).unwrap_or_default().iter().collect();
        for w in text.split_whitespace() {
            if w.starts_with("--") {
                break;
            }
            words.push(w.to_string());
        }
    }
    words.join(" ")
}

/// Steps of a clause's body shown in a table, at most, in characters.
const THEN_WIDTH: usize = 56;

/// A column's width, at most; a cell wider has what follows it after it.
const COLUMN_WIDTH: usize = 44;

/// A clause as the table view reads it from where it is written.
#[derive(Default)]
struct Row {
    /// The types its signature names, as written.
    inputs: String,
    /// The names its guard gives its inputs, if it names them.
    named: Option<Vec<String>>,
    /// Its guards' tests.
    when: String,
    body: Vec<String>,
    /// What it leaves, if it was checked where defined.
    leaves: Option<Vec<Type>>,
    /// Whether it fails, by `fail`, as it is meant to.
    fails: bool,
    /// Whether its check failed where defined.
    broke: bool,
    /// How many inputs it takes, if it was checked where defined.
    count: Option<usize>,
}

impl Row {
    /// The names it gives all its inputs, by its guard or its body's
    /// bracket.
    fn names(&self) -> Option<Vec<String>> {
        let all = |ns: &Vec<String>| self.count == Some(ns.len());
        match &self.named {
            Some(ns) if all(ns) => Some(ns.clone()),
            _ => wrapped(&self.body).map(|w| w.0).filter(all),
        }
    }
}

/// Families as the table view shows them (doc/design/VIEWS.md 5): each
/// word defined in `src`, its clauses a table of when each applies and
/// what it does, in the order they are chosen, by types and then by
/// guards in the order defined, one with no guard last, otherwise. What
/// they share, inputs, names or what they leave, is written once above.
pub fn tables(views: &[View], src: &str, types: &Types) -> String {
    let lines: Vec<Vec<char>> = src.split('\n').map(|l| l.chars().collect()).collect();
    let mut families: Vec<(&str, Vec<Row>)> = Vec::new();
    for v in views {
        let r = row(v, &lines);
        let k = match families.iter().position(|f| *f.0 == *v.name) {
            Some(k) => k,
            None => {
                families.push((&v.name, Vec::new()));
                families.len() - 1
            }
        };
        let rows = &mut families[k].1;
        // One defined again for the same inputs and guards replaces it.
        match rows
            .iter()
            .position(|o| o.inputs == r.inputs && o.when == r.when)
        {
            Some(i) => rows[i] = r,
            None => rows.push(r),
        }
    }
    let mut out = String::new();
    for (name, rows) in families {
        out.push_str(&table(name, order(rows), types));
    }
    out
}

/// Rows in the order they are chosen: by inputs as first written, and of
/// the same inputs, those with guards as defined, then the one without,
/// `otherwise` where there are others.
fn order(rows: Vec<Row>) -> Vec<Row> {
    let mut inputs: Vec<String> = Vec::new();
    for r in &rows {
        if !inputs.contains(&r.inputs) {
            inputs.push(r.inputs.clone());
        }
    }
    let mut rows: Vec<Option<Row>> = rows.into_iter().map(Some).collect();
    let mut out = Vec::new();
    for i in inputs {
        let n = out.len();
        for guarded in [true, false] {
            for r in rows.iter_mut() {
                if r.as_ref()
                    .is_some_and(|r| r.inputs == i && r.when.is_empty() != guarded)
                {
                    out.push(r.take().expect("some"));
                }
            }
        }
        if out.len() - n > 1 {
            for r in &mut out[n..] {
                if r.when.is_empty() {
                    r.when = "otherwise".into();
                }
            }
        }
    }
    out
}

/// What clauses leave, as one family leaves it: a literal takes the type
/// the others give in its place (MACHINE.md, "Guards: the choice at run
/// time").
fn joined(a: &[Type], b: &[Type], types: &Types) -> Option<Vec<Type>> {
    if a.len() != b.len() {
        return None;
    }
    let one = |(&x, &y)| match () {
        _ if x == y || types.is_literal(y) => Some(x),
        _ if types.is_literal(x) => Some(y),
        _ => None,
    };
    a.iter().zip(b).map(one).collect()
}

/// Types as a check writes them, `< i64 string >`.
fn check_text(ts: &[Type], types: &Types) -> String {
    let names: Vec<String> = ts.iter().map(|&t| types.name(t)).collect();
    match names.is_empty() {
        true => "< >".into(),
        false => format!("< {} >", names.join(" ")),
    }
}

fn table(name: &str, rows: Vec<Row>, types: &Types) -> String {
    let first = &rows[0].inputs;
    let inputs = rows.iter().all(|r| r.inputs == *first).then_some(first);
    // What all the clauses that do not fail leave, if they leave one
    // thing; one known only where it is applied leaves what the others do.
    let known = |r: &&Row| !r.fails && (r.broke || r.leaves.is_some());
    let mut left = rows.iter().filter(known);
    let leaves = match left.next() {
        None => None,
        Some(f) => left.try_fold(f.leaves.clone().filter(|_| !f.broke), |acc, r| {
            let l = r.leaves.as_ref().filter(|_| !r.broke)?;
            Some(Some(joined(acc.as_ref()?, l, types)?))
        }),
    };
    let leaves = leaves.flatten().map(|l| check_text(&l, types));
    let column = leaves.is_none()
        && rows
            .iter()
            .any(|r| !r.fails && (r.broke || r.leaves.is_some()));
    let named: Vec<Vec<String>> = rows.iter().filter_map(Row::names).collect();
    let names = named
        .first()
        .filter(|f| named.iter().all(|n| n == *f))
        .cloned();
    let mut out = format!("{name}:");
    if let Some(i) = inputs.as_ref().filter(|i| !i.is_empty()) {
        out.push_str(&format!(" < {i} >."));
    }
    if let Some(l) = &leaves {
        out.push_str(&format!(" … {l}."));
    }
    out.push('\n');
    if let Some(ns) = &names {
        out.push_str(&format!("  [ {} | … ]\n", ns.join(" ")));
    }
    let mut columns: Vec<(&str, Vec<String>)> = Vec::new();
    if inputs.is_none() {
        let cells = rows.iter().map(|r| format!("< {} >", r.inputs)).collect();
        columns.push(("inputs", cells));
    }
    if rows.iter().any(|r| !r.when.is_empty()) {
        columns.push(("when", rows.iter().map(|r| when(r, &names)).collect()));
    }
    columns.push(("then", rows.iter().map(|r| then(r, &names)).collect()));
    if column {
        let cell = |r: &Row| match &r.leaves {
            _ if r.fails => String::new(),
            _ if r.broke => "?".into(),
            Some(l) => check_text(l, types),
            None => String::new(),
        };
        columns.push(("leaves", rows.iter().map(cell).collect()));
    }
    let widths: Vec<usize> = columns
        .iter()
        .map(|(title, cells)| {
            let w = cells
                .iter()
                .map(|c| c.chars().count())
                .filter(|&w| w <= COLUMN_WIDTH);
            w.chain([title.len()]).max().unwrap_or(0)
        })
        .collect();
    let line = |cells: Vec<&str>| {
        let mut l = String::from("  ");
        let last = cells.len() - 1;
        for (k, c) in cells.into_iter().enumerate() {
            l.push_str(c);
            if k < last {
                let pad = widths[k].saturating_sub(c.chars().count());
                l.push_str(&" ".repeat(pad + 2));
            }
        }
        format!("{}\n", l.trim_end())
    };
    if columns.len() > 1 {
        out.push_str(&line(columns.iter().map(|c| c.0).collect()));
    }
    for k in 0..rows.len() {
        out.push_str(&line(columns.iter().map(|c| c.1[k].as_str()).collect()));
    }
    out
}

/// A row's guards, without the names its family's inputs are given above.
fn when(r: &Row, names: &Option<Vec<String>>) -> String {
    match &r.named {
        Some(ns) if Some(ns) != names.as_ref() => format!("[ {} | {} ] ?", ns.join(" "), r.when),
        _ => r.when.clone(),
    }
}

/// A row's body, without a bracket naming the inputs as they are named
/// above, cut short if long; one that fails, its message.
fn then(r: &Row, names: &Option<Vec<String>>) -> String {
    let words = match wrapped(&r.body) {
        Some((ns, inner, rest)) if r.fails || Some(&ns) == names.as_ref() => [inner, rest].concat(),
        _ => r.body.clone(),
    };
    if r.fails {
        let why = words.iter().find(|w| w.starts_with('"'));
        return cut(&format!("fails {}", why.map_or("", |w| w.as_str())));
    }
    // What it leaves is said beside it, or above.
    cut(&unchecked(&words).join(" "))
}

/// Words without a last check, `< parse >.`, which says what they leave.
fn unchecked(words: &[String]) -> &[String] {
    match words.iter().rposition(|w| w == "<") {
        Some(o)
            if words.last().is_some_and(|w| w == ">.")
                && closing(words, o) == Some(words.len() - 1) =>
        {
            &words[..o]
        }
        _ => words,
    }
}

/// Text cut short at the width of a body in a table.
fn cut(text: &str) -> String {
    match text.char_indices().nth(THEN_WIDTH) {
        Some((at, _)) => format!("{} …", text[..at].trim_end()),
        None => text.to_string(),
    }
}

/// A body that is a bracket naming its inputs, applied, `[ a b | … ] .`:
/// the names, the words inside, and those after.
fn wrapped(body: &[String]) -> Option<(Vec<String>, Vec<String>, Vec<String>)> {
    if body.first()? != "[" {
        return None;
    }
    let e = closing(body, 0)?;
    if body.get(e + 1)? != "." {
        return None;
    }
    let inner = &body[1..e];
    let bar = inner.iter().position(|w| w == "|")?;
    Some((
        inner[..bar].to_vec(),
        inner[bar + 1..].to_vec(),
        body[e + 2..].to_vec(),
    ))
}

/// A clause read from where it is written, `name: < inputs guards >. body`.
fn row(v: &View, lines: &[Vec<char>]) -> Row {
    let ws = words(&between(lines, v.at, v.end));
    let mut r = Row {
        count: v.steps.as_ref().and_then(|s| s.first()).map(|s| s.1.len()),
        leaves: v.steps.as_ref().and_then(|s| s.last()).map(|s| s.1.clone()),
        broke: v.fails.is_some(),
        ..Row::default()
    };
    // Stopped, what it leaves is known where it is applied, unless its
    // last check says.
    if v.stops.is_some() || v.steps.is_none() {
        r.leaves.clone_from(&v.outs);
    }
    let mut i = 1;
    if ws.get(1).is_some_and(|w| w == "<")
        && let Some(j) = closing(&ws, 1)
        && ws[j] == ">."
    {
        let sig = &ws[2..j];
        let (mut kinds, mut tests) = (Vec::new(), Vec::new());
        let mut k = 0;
        while k < sig.len() {
            if sig[k] == "["
                && let Some(e) = closing(sig, k)
                && sig.get(e + 1).is_some_and(|w| w == "?")
            {
                let inner = &sig[k + 1..e];
                match inner.iter().position(|w| w == "|") {
                    Some(bar) => {
                        r.named = Some(inner[..bar].to_vec());
                        tests.push(inner[bar + 1..].join(" "));
                    }
                    None => tests.push(inner.join(" ")),
                }
                k = e + 2;
            } else if sig[k].len() > 1 && sig[k].ends_with('?') {
                tests.push(sig[k].clone());
                k += 1;
            } else {
                kinds.push(sig[k].clone());
                k += 1;
            }
        }
        r.inputs = kinds.join(" ");
        r.when = tests.join("  ");
        i = j + 1;
    }
    r.body = ws.get(i..).unwrap_or_default().to_vec();
    let inner = wrapped(&r.body).map(|(_, inner, rest)| [inner, rest].concat());
    let done = unchecked(inner.as_ref().unwrap_or(&r.body));
    r.fails = done.last().is_some_and(|w| w == "fail");
    r
}

/// The bracket closing the one opened at `open`.
fn closing(ws: &[String], open: usize) -> Option<usize> {
    let mut depth = 0;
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

/// Words, a string one however many spaces it holds.
fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut escaped) = (false, false);
    for c in text.chars() {
        if quoted {
            word.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = false,
                _ => {}
            }
        } else if c.is_whitespace() {
            if !word.is_empty() {
                out.push(std::mem::take(&mut word));
            }
        } else {
            quoted = c == '"';
            word.push(c);
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}
