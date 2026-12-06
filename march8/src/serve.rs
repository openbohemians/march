//! `march8 serve`: a page for writing March with its views beside it
//! (doc/design/VIEWS.md 6). It serves one file, at 127.0.0.1 only: the
//! page, the file, the views of what is typed, and saving it. A file whose
//! name ends in `.store` is a store (doc/design/STORE.md 12): the page is
//! given its text, and what is saved is read back into the store.

use crate::Session;
use crate::error::Pos;
use crate::show::{self, Steps, Table};
use crate::stage::namespace_of;
use crate::store::{self, Store};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

/// The page, in the binary so nothing needs hosting.
const PAGE: &str = include_str!("serve.html");

/// The page's font, Adwaita Mono, from GNOME's adwaita-fonts 51.0 under the
/// SIL Open Font License (fonts/LICENSE), cut to the characters March uses:
/// `pyftsubset AdwaitaMono-Regular.ttf --flavor=woff --layout-features='*'
/// --unicodes=U+0020-007E,U+00A0-017F,U+0370-03FF,U+2000-206F,U+2070-209F,
/// U+20A0-20CF,U+2100-214F,U+2190-21FF,U+2200-22FF,U+2300-23FF,U+2500-257F,
/// U+25A0-25FF,U+27C0-27EF,U+FFFD`, and the same for Bold and Italic, the
/// italic for the names a bracket gives its inputs (doc/design/VIEWS.md 13).
const FONTS: [(&str, &[u8]); 3] = [
    (
        "/fonts/AdwaitaMono-Regular.woff",
        include_bytes!("fonts/AdwaitaMono-Regular.woff"),
    ),
    (
        "/fonts/AdwaitaMono-Bold.woff",
        include_bytes!("fonts/AdwaitaMono-Bold.woff"),
    ),
    (
        "/fonts/AdwaitaMono-Italic.woff",
        include_bytes!("fonts/AdwaitaMono-Italic.woff"),
    ),
];

/// The font at `path`, if it is one of the page's.
pub fn font(path: &str) -> Option<&'static [u8]> {
    FONTS
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, bytes)| *bytes)
}

/// Requests read at most, so a stray one cannot fill memory.
const BODY: usize = 16 << 20;

/// Serves the file at `path` on `port` until stopped.
pub fn serve(path: &str, port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    // The core's views, the same each time, made once.
    let core: Arc<str> = core().into();
    println!("march8 serve: http://127.0.0.1:{port}/  {path}");
    // Each connection on its own thread, and one that says nothing let go:
    // a browser opens connections ahead of asking on them, and one waited
    // on would keep the rest from being answered.
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let (path, core) = (path.to_string(), core.clone());
        std::thread::spawn(move || {
            let r = stream
                .set_read_timeout(Some(QUIET))
                .and_then(|()| answer(&mut stream, &path, &core));
            if let Err(e) = r
                && !matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
            {
                eprintln!("march8 serve: {e}");
            }
        });
    }
    Ok(())
}

/// How long a connection may say nothing before it is let go.
const QUIET: Duration = Duration::from_secs(10);

fn answer(stream: &mut TcpStream, path: &str, core: &str) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = header.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            length = v.trim().parse().unwrap_or(0);
        }
    }
    if length > BODY {
        return reply(stream, "413 Too Large", "text/plain", "too large");
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8_lossy(&body);
    match (method, target) {
        ("GET", "/") => reply(stream, "200 OK", "text/html; charset=utf-8", PAGE),
        ("GET", "/source") => reply(stream, "200 OK", "application/json", source(path)),
        ("POST", "/views") => reply(stream, "200 OK", "application/json", views(&body)),
        ("POST", "/save") => reply(stream, "200 OK", "application/json", save(path, &body)),
        ("POST", "/rename") => reply(stream, "200 OK", "application/json", rename(path, &body)),
        ("GET", "/core") => reply(stream, "200 OK", "application/json", core),
        ("GET", target) if target.starts_with("/fonts/") => match font(target) {
            Some(bytes) => reply(stream, "200 OK", "font/woff", bytes),
            None => reply(stream, "404 Not Found", "text/plain", "no such font"),
        },
        _ => reply(stream, "404 Not Found", "text/plain", "no such page"),
    }
}

fn reply(
    stream: &mut TcpStream,
    status: &str,
    kind: &str,
    body: impl AsRef<[u8]>,
) -> std::io::Result<()> {
    let body = body.as_ref();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn is_store(path: &str) -> bool {
    path.ends_with(".store")
}

fn hex(id: [u8; 32]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// The text the page is given, as JSON, with the path it is from: a
/// file's, or a store's written out, with the store's identity. A file or
/// store not there yet is empty, made when first saved.
pub fn source(path: &str) -> String {
    let (text, id) = if is_store(path) && std::path::Path::new(path).exists() {
        match Store::load(std::path::Path::new(path)) {
            Ok(st) => (st.export(true), saved(&st)),
            Err(e) => {
                let e = format!("not read: {e}");
                return format!("{{\"path\":{},\"error\":{}}}", quote(path), quote(&e));
            }
        }
    } else {
        (
            std::fs::read_to_string(path).unwrap_or_default(),
            "null".into(),
        )
    };
    format!(
        "{{\"path\":{},\"text\":{},\"store\":{id}}}",
        quote(path),
        quote(&text)
    )
}

/// Saves the page's text, and answers as JSON whether it did. A file is
/// written as it is. A store is made from the text, only if it compiles,
/// and saved after the store's last save (STORE.md 13): the answer then has
/// the store written out again, which the page shows, since the store
/// keeps words and their order, not every blank line, its new identity and
/// how many saves it has.
pub fn save(path: &str, text: &str) -> String {
    let refused = |e: String| format!("{{\"saved\":false,\"error\":{}}}", quote(&e));
    if !is_store(path) {
        return match std::fs::write(path, text) {
            Ok(()) => "{\"saved\":true}".into(),
            Err(e) => refused(e.to_string()),
        };
    }
    let made = std::panic::catch_unwind(|| {
        store::add(std::path::Path::new(path), text).map_err(|e| e.to_string())
    });
    match made {
        Ok(Ok(st)) => format!(
            "{{\"saved\":true,\"text\":{},\"store\":{}}}",
            quote(&st.export(true)),
            saved(&st)
        ),
        Ok(Err(e)) => refused(e),
        Err(_) => refused("march8 panicked: a bug in march8".into()),
    }
}

/// A word renamed in the store at `path`, the body its old name and its
/// new on two lines (doc/design/STORE.md 14): the store's text given back,
/// each clause showing the new name where it applies the word, as `save`
/// gives it; or why not. A file has no names apart from its text.
pub fn rename(path: &str, body: &str) -> String {
    let refused = |e: String| format!("{{\"saved\":false,\"error\":{}}}", quote(&e));
    if !is_store(path) {
        return refused(
            "a word is renamed in a store: in a file, its name is only its text".into(),
        );
    }
    let mut lines = body.lines();
    let (Some(from), Some(to)) = (lines.next(), lines.next()) else {
        return refused("a word's name and its new one, on two lines".into());
    };
    let (from, to) = (from.trim(), to.trim());
    let made = std::panic::catch_unwind(|| {
        store::rename(std::path::Path::new(path), from, to).map_err(|e| e.to_string())
    });
    match made {
        Ok(Ok(st)) => format!(
            "{{\"saved\":true,\"text\":{},\"store\":{}}}",
            quote(&st.export(true)),
            saved(&st)
        ),
        Ok(Err(e)) => refused(e),
        Err(_) => refused("march8 panicked: a bug in march8".into()),
    }
}

/// A store's identity and how many saves it has, as JSON.
fn saved(st: &Store) -> String {
    let n = st.saves().map_or(0, |s| s.len());
    format!("{{\"id\":{},\"saves\":{n}}}", quote(&hex(st.identity())))
}

/// The views of source, as JSON: each clause's steps, each word's table,
/// and the error compiling it stopped at, if any. A fresh session each
/// time, so what was typed before leaves nothing; a panic is an error.
pub fn views(src: &str) -> String {
    let run = std::panic::catch_unwind(|| {
        let mut s = Session::new();
        let (views, r) = s.viewed(src);
        let types = &s.stage.types;
        let steps = show::steps(&views, src, types);
        let tables = show::families(&views, src, types);
        let error = match r {
            Ok(()) => "null".to_string(),
            Err(e) => format!(
                "{{\"message\":{},\"at\":{}}}",
                quote(&e.to_string()),
                e.pos.map_or("null".into(), at)
            ),
        };
        let spaces = list(s.stage.listed().into_iter().map(|(ns, i, e)| {
            let names = |ps: Option<std::rc::Rc<[std::rc::Rc<str>]>>| {
                ps.map_or("null".into(), |ps| {
                    format!("[{}]", list(ps.iter().map(|p| quote(p))))
                })
            };
            format!(
                "{{\"path\":{},\"imports\":{},\"exports\":{}}}",
                quote(&ns),
                names(i),
                names(e)
            )
        }));
        format!(
            "{{\"steps\":[{}],\"tables\":[{}],\"spaces\":[{spaces}],\"error\":{error}}}",
            list(steps.iter().map(steps_json)),
            list(tables.iter().map(table_json)),
        )
    });
    run.unwrap_or_else(|_| {
        "{\"steps\":[],\"tables\":[],\"spaces\":[],\"error\":{\"message\":\"march8 panicked: a bug in march8\",\"at\":null}}".into()
    })
}

/// The core's views, as JSON, as the views of a source are: each clause
/// the core defines, each word a table, read from core.march.
pub fn core() -> String {
    let (s, views) = Session::core_viewed();
    let types = &s.stage.types;
    let steps = show::steps(&views, crate::CORE, types);
    let tables = show::families(&views, crate::CORE, types);
    format!(
        "{{\"steps\":[{}],\"tables\":[{}],\"spaces\":[],\"error\":null}}",
        list(steps.iter().map(steps_json)),
        list(tables.iter().map(table_json)),
    )
}

fn steps_json(c: &Steps) -> String {
    let steps = match &c.steps {
        None => "null".into(),
        Some(ss) => format!(
            "[{}]",
            list(ss.iter().map(|s| format!(
                "{{\"at\":{},\"text\":{},\"stack\":[{}],\"mark\":{}}}",
                at(s.at),
                quote(&s.text),
                list(s.stack.iter().map(|t| quote(t))),
                s.mark.map_or("null".into(), quote)
            )))
        ),
    };
    let sig = c.sig.as_ref().map_or("null".into(), |g| {
        format!(
            "{{\"inputs\":{},\"guards\":[{}],\"labels\":[{}]}}",
            quote(&g.inputs),
            list(g.guards.iter().map(|w| quote(w))),
            list(g.labels.iter().map(|w| quote(w)))
        )
    });
    let leaves = c.leaves.as_ref().map_or("null".into(), |ls| {
        format!("[{}]", list(ls.iter().map(|t| quote(t))))
    });
    let context = c.context.as_ref().map_or("null".into(), |x| {
        format!(
            "{{\"inputs\":[{}],\"conditions\":[{}]}}",
            list(x.ins.iter().map(|t| quote(t))),
            list(x.conditions.iter().map(|w| quote(w)))
        )
    });
    format!(
        "{{\"name\":{},\"at\":{},\"end\":{},\"text\":{},\"steps\":{steps},\
         \"sig\":{sig},\"leaves\":{leaves},\"context\":{context}}}",
        quote(&c.name),
        at(c.at),
        at(c.end),
        quote(&c.text)
    )
}

fn table_json(t: &Table) -> String {
    let columns = list(t.columns.iter().map(|(title, cells)| {
        format!(
            "{{\"title\":{},\"cells\":[{}]}}",
            quote(title),
            list(cells.iter().map(|c| quote(c)))
        )
    }));
    format!(
        "{{\"name\":{},\"ns\":{},\"head\":{},\"names\":{},\"columns\":[{columns}],\"ats\":[{}]}}",
        quote(&t.name),
        quote(namespace_of(&t.name)),
        quote(&t.head),
        t.names.as_deref().map_or("null".into(), quote),
        list(t.ats.iter().map(|&p| at(p)))
    )
}

fn at(p: Pos) -> String {
    format!("[{},{}]", p.line, p.col)
}

fn list(items: impl Iterator<Item = String>) -> String {
    items.collect::<Vec<_>>().join(",")
}

/// Text as a JSON string.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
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
