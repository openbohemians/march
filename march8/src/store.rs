//! The store (doc/design/STORE.md): a program kept as a tree of namespaces,
//! each a merkle-champ map of its words. A clause is its code, the Low Stack
//! of its signature and body with each name it applies replaced by the
//! identities of the words that name finds where the clause is defined, and
//! its labels beside it: its text as written, its comment, and the path each
//! reference was written as. So a word's identity covers everything beneath
//! it, and names are labels: renaming one changes no code.
//!
//! A store is kept in one file, a merkle-champ pack whose root is its last
//! save: each save the root it saved, the save before it, and when, so
//! every version saved stays until purged (STORE.md 6, 13).

use crate::error::Pos;
use crate::read::{self, Tok, Token};
use crate::stage;
use crate::symbols::Symbols;
use crate::{CORE, Session};
use merkle_champ::{
    ChampMap, Decode, DecodeError, Identify, Identity, Loader, Objects, Sink, pack, read_tagged,
    write_tagged,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::error::Error;
use std::rc::Rc;

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// A namespace: its words, the namespaces below it by their last part, and
/// in the root its order and the core's identity.
pub type Namespace = ChampMap<String, Entry>;

/// The key of the root's order.
pub const ORDER: &str = "order#";
/// The key of the identity of the core a store was made with.
pub const CORE_ID: &str = "core#";
/// The word the code outside the clauses is (doc/design/VIEWS.md 10).
pub const MAIN: &str = "main";

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Word(Word),
    Space(Namespace),
    Order(Vec<Item>),
    Id(Identity),
}

/// A word's own id: random, given when the word is first added, and kept
/// while it is renamed, moved or changed (STORE.md 15).
pub type WordId = [u8; 16];

/// A word: its id, none in a store from before words had them; the
/// identity of its code, which references to it hold; and its clauses in
/// the order they are tried.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub id: Option<WordId>,
    pub code: Identity,
    pub clauses: Vec<Clause>,
}

/// A clause: the identity of its code, and its labels.
#[derive(Clone, Debug, PartialEq)]
pub struct Clause {
    pub code: Identity,
    /// Its text as written, from after its word's name, without the names
    /// of the store's words it applies: each is put back as the path the
    /// store has for the word now, so renaming a word changes no clause
    /// (STORE.md 14).
    pub text: String,
    /// The `--` lines just above it, without their dashes.
    pub comment: String,
    /// Each name it applies, in the order its code applies them.
    pub refs: Vec<Applied>,
}

/// A name a clause applies, as its labels keep it.
#[derive(Clone, Debug, PartialEq)]
pub enum Applied {
    /// Left in the text as written: a word of the core's or of march8's,
    /// or a name that found none.
    Written(String),
    /// A word of the store's, taken out of the text: where in the text its
    /// name goes, in bytes; what of the word's path was not written there,
    /// `math.` for `sq` written for `math.sq` by an import, or none for a
    /// word of the clause's own namespace, written by its last part
    /// wherever the clause is; and the id of the word it was written as,
    /// which two words with the same code tell apart (STORE.md 15), none in
    /// a store from before words had ids.
    Word {
        at: usize,
        less: Option<String>,
        word: Option<WordId>,
    },
}

/// What the root's order holds: a word, by its path; a comment on its own;
/// a blank line; and the code outside the clauses.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Word(String),
    Note(String),
    Break,
    Main,
}

/// A store as it is held: its root; the objects its words' code is, and
/// every save's; and its last save, if it has been saved.
#[derive(Clone)]
pub struct Store {
    pub root: Namespace,
    pub objects: Objects,
    pub head: Option<Identity>,
}

/// A save: the root it saved, the save before it, and when, in seconds
/// since 1970, 0 for a store saved before saves were kept. Kept among the
/// store's objects by its identity, as everything else is.
#[derive(Clone, Debug, PartialEq)]
pub struct Save {
    pub id: Identity,
    pub root: Identity,
    pub previous: Option<Identity>,
    pub time: u64,
}

const SAVE: &[u8] = b"march8/save/v1\n";

fn save_bytes(root: Identity, previous: Option<Identity>, time: u64) -> Vec<u8> {
    let mut b = SAVE.to_vec();
    b.extend(root);
    match previous {
        Some(p) => {
            b.push(1);
            b.extend(p);
        }
        None => b.push(0),
    }
    b.extend(time.to_le_bytes());
    b
}

impl Save {
    /// The save whose identity is `id`, if it is one.
    pub fn read(id: &Identity, objects: &Objects) -> Option<Save> {
        let b = objects.get(id)?.strip_prefix(SAVE)?;
        let root = b.get(..32)?.try_into().ok()?;
        let (previous, rest) = match b.get(32)? {
            0 => (None, b.get(33..)?),
            1 => (Some(b.get(33..65)?.try_into().ok()?), b.get(65..)?),
            _ => return None,
        };
        let time = u64::from_le_bytes(rest.try_into().ok()?);
        Some(Save {
            id: *id,
            root,
            previous,
            time,
        })
    }
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A new word's id: random, the clock, the process and a count mixed in as
/// well, so that two made at once differ.
fn new_word_id() -> WordId {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static MADE: AtomicU64 = AtomicU64::new(0);
    let mut h = Sha256::new();
    let random = std::collections::hash_map::RandomState::new();
    for k in 0..2u8 {
        let mut x = random.build_hasher();
        x.write_u8(k);
        Digest::update(&mut h, x.finish().to_le_bytes());
    }
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    Digest::update(&mut h, time.to_le_bytes());
    Digest::update(&mut h, std::process::id().to_le_bytes());
    Digest::update(&mut h, MADE.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.finalize()[..16].try_into().expect("16 bytes")
}

/// A time in seconds since 1970 as a date and time in UTC,
/// `2026-12-03 07:41 UTC`, or `unknown` for 0.
pub fn when(time: u64) -> String {
    if time == 0 {
        return "unknown".into();
    }
    // Days to a civil date (Howard Hinnant's algorithm).
    let days = (time / 86400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let secs = time % 86400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        secs / 3600,
        secs % 3600 / 60
    )
}

impl Store {
    /// A save of the store as it is now, after its last, at `time`; none
    /// if its last saved the same root.
    pub fn record(&mut self, time: u64) {
        let root = self.root.save(&mut self.objects);
        let last = self.head.and_then(|h| Save::read(&h, &self.objects));
        if last.is_some_and(|l| l.root == root) {
            return;
        }
        self.head = Some(self.objects.insert(save_bytes(root, self.head, time)));
    }

    /// Its saves, the last first.
    pub fn saves(&self) -> Result<Vec<Save>> {
        let mut out = Vec::new();
        let mut at = self.head;
        while let Some(id) = at {
            let save = Save::read(&id, &self.objects).ok_or("a save missing from the store")?;
            at = save.previous;
            out.push(save);
        }
        Ok(out)
    }

    /// The root a save saved.
    pub fn root_of(&self, save: &Save) -> Result<Namespace> {
        Ok(Namespace::load(&save.root, &self.objects).map_err(|e| format!("{e:?}"))?)
    }

    /// The store as a save had it, its saves up to that one.
    pub fn at(&self, save: &Save) -> Result<Store> {
        Ok(Store {
            root: self.root_of(save)?,
            objects: self.objects.clone(),
            head: Some(save.id),
        })
    }

    /// This store carrying on another's saves, after them, and keeping
    /// everything they reach.
    pub fn after(mut self, old: Store) -> Store {
        self.objects.extend(old.objects);
        self.head = old.head;
        self
    }

    pub fn identity(&self) -> Identity {
        self.root.identity()
    }

    /// The entry at a path, `math.sq`, or a word of the root.
    pub fn get(&self, path: &str) -> Option<&Entry> {
        let mut parts = path.split('.').peekable();
        let mut map = &self.root;
        while let Some(part) = parts.next() {
            let e = map.get(&part.to_string())?;
            if parts.peek().is_none() {
                return Some(e);
            }
            match e {
                Entry::Space(m) => map = m,
                _ => return None,
            }
        }
        None
    }

    /// The words of the store, each by its path.
    pub fn words(&self) -> Vec<(String, &Word)> {
        words_of(&self.root)
    }

    /// The store as one merkle-champ pack of everything it holds, its root
    /// its last save, or its root namespace if it has not been saved.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut objects = self.objects.clone();
        let root = self.root.save(&mut objects);
        let top = self.head.unwrap_or(root);
        Ok(pack::encode(&[top], &objects).map_err(|e| e.to_string())?)
    }

    /// A store from its pack. One packed before saves were kept, its root
    /// a namespace, is taken as saved once, at a time unknown.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let pack = pack::decode(bytes).map_err(|e| e.to_string())?;
        let top = *pack.roots.first().ok_or("a store with no root")?;
        let mut objects = pack.objects;
        let (root, head) = match Save::read(&top, &objects) {
            Some(save) => (save.root, Some(top)),
            None => (top, Some(objects.insert(save_bytes(top, None, 0)))),
        };
        let map = Namespace::load(&root, &objects).map_err(|e| format!("{e:?}"))?;
        Ok(Store {
            root: map,
            objects,
            head,
        })
    }

    /// The store saved, after its last save, and kept in one file, written
    /// beside it and renamed over it, so a failure leaves the old one whole.
    pub fn save(&mut self, path: &std::path::Path) -> Result<()> {
        self.record(now());
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, self.to_bytes()?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn load(path: &std::path::Path) -> Result<Self> {
        Self::from_bytes(&std::fs::read(path)?)
    }

    /// The store written out as text: the root's order, each word's
    /// clauses with their comments above them, and the code outside the
    /// clauses where it was, unless `main` is false.
    pub fn export(&self, main: bool) -> String {
        let mut out = String::new();
        let order = match self.root.get(&ORDER.to_string()) {
            Some(Entry::Order(items)) => items.clone(),
            _ => Vec::new(),
        };
        let mut written = HashSet::new();
        let names = Names::with(&self.root, HashMap::new());
        let clauses = |p: &str, w: &Word, out: &mut String| {
            for c in &w.clauses {
                commented(&c.comment, out);
                out.push_str(&shown(&self.objects, &names, p, w, c));
                out.push('\n');
            }
        };
        for item in &order {
            match item {
                Item::Break => out.push('\n'),
                Item::Note(n) => commented(n, &mut out),
                Item::Word(p) => {
                    if let Some(Entry::Word(w)) = self.get(p) {
                        clauses(p, w, &mut out);
                        written.insert(p.clone());
                    }
                }
                Item::Main => {
                    if main && let Some(Entry::Word(w)) = self.root.get(&MAIN.to_string()) {
                        clauses(MAIN, w, &mut out);
                    }
                    written.insert(MAIN.to_string());
                }
            }
        }
        // Words the order does not name, by their paths.
        let mut rest: Vec<_> = self
            .words()
            .into_iter()
            .filter(|(p, _)| !written.contains(p))
            .collect();
        rest.sort_by(|a, b| a.0.cmp(&b.0));
        for (p, w) in rest {
            clauses(&p, w, &mut out);
        }
        out
    }
}

/// The words of a namespace and those below it, each by its path.
pub fn words_of(root: &Namespace) -> Vec<(String, &Word)> {
    fn walk<'a>(map: &'a Namespace, at: &str, out: &mut Vec<(String, &'a Word)>) {
        for (k, e) in map.iter() {
            let path = if at.is_empty() {
                k.clone()
            } else {
                format!("{at}.{k}")
            };
            match e {
                Entry::Word(w) => out.push((path, w)),
                Entry::Space(m) => walk(m, &path, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(root, "", &mut out);
    out
}

/// A program read into the store at `path`, as `store add` and the page's
/// saving do: made from `src`, carrying on the saves of the store there,
/// if there is one, and saved. Nothing an earlier save reaches is lost.
pub fn add(path: &std::path::Path, src: &str) -> Result<Store> {
    let mut st = match path.exists() {
        true => {
            let old = Store::load(path)?;
            build_on(src, &old)?.after(old)
        }
        false => build(src)?,
    };
    st.save(path)?;
    Ok(st)
}

/// The store at `path` as save `n` had it, counted from the first, saved
/// again after its last: an undo that keeps everything.
pub fn restore(path: &std::path::Path, n: usize) -> Result<Store> {
    let mut st = Store::load(path)?;
    let saves = st.saves()?;
    let save = numbered(&saves, n)?;
    st.root = st.root_of(save)?;
    st.save(path)?;
    Ok(st)
}

/// Save `n` of a store's saves, the last first, counted from the first.
pub fn numbered(saves: &[Save], n: usize) -> Result<&Save> {
    let count = saves.len();
    if n == 0 || n > count {
        return Err(format!("no save {n}: the store has saves 1 to {count}").into());
    }
    Ok(&saves[count - n])
}

/// The store at `path` with the word at `from` renamed `to`, saved after
/// its last save (STORE.md 14).
pub fn rename(path: &std::path::Path, from: &str, to: &str) -> Result<Store> {
    let mut st = renamed(Store::load(path)?, from, to)?;
    st.save(path)?;
    Ok(st)
}

/// A store with the word at `from` renamed `to`, or moved, if `to` is in
/// another namespace: its entry put at its new path and the order naming it
/// there, and nothing else, since no clause keeps the name of a word of
/// the store's (STORE.md 14). Refused if the text it is shown as would not
/// read back as the same code: where a name would find other words than
/// it does.
pub fn renamed(mut st: Store, from: &str, to: &str) -> Result<Store> {
    if from == MAIN || to == MAIN {
        return Err("`main` is the code outside the clauses, and has no name to change".into());
    }
    let Some(Entry::Word(w)) = st.get(from).cloned() else {
        return Err(format!("the store has no word `{from}`").into());
    };
    if st.get(to).is_some() {
        return Err(format!("`{to}` is in the store already").into());
    }
    let parts: Vec<&str> = to.split('.').collect();
    let named = |p: &&str| {
        let none = Symbols::parse("").expect("an empty table");
        let one = read::read_symbolic(p, &none)
            .is_ok_and(|t| t.len() == 1 && t[0].tok == Tok::Name((*p).into()));
        one && !p.contains(['.', ':', '\'']) && !read::is_variable(p)
    };
    if !parts.iter().all(named) {
        return Err(format!("`{to}` is not a word's name").into());
    }
    take(&mut st.root, &from.split('.').collect::<Vec<_>>());
    put(&mut st.root, &parts, Entry::Word(w))?;
    if let Some(Entry::Order(items)) = st.root.get(&ORDER.to_string()).cloned() {
        let items = items
            .into_iter()
            .map(|i| match i {
                Item::Word(p) if p == from => Item::Word(to.to_string()),
                i => i,
            })
            .collect();
        st.root.insert(ORDER.into(), Entry::Order(items));
    }
    // Read back, the text it is shown as must be the same code.
    let last = parts.last().expect("a part");
    let core = core_names()?;
    let hint = match core.values().any(|p| p.strip_prefix("core.") == Some(last)) {
        true => format!("; `{last}` is a word of the core's as well"),
        false => String::new(),
    };
    let back = build_on(&st.export(true), &st)
        .map_err(|e| format!("renamed, the program would not compile{hint}: {e}"))?;
    let codes = |s: &Store| -> BTreeMap<String, Identity> {
        s.words().into_iter().map(|(p, w)| (p, w.code)).collect()
    };
    let (now, read) = (codes(&st), codes(&back));
    if let Some(p) = now
        .keys()
        .chain(read.keys())
        .find(|p| now.get(*p) != read.get(*p))
    {
        return Err(format!(
            "renamed, `{p}` would apply other words than it does: `{to}` would find \
             other words too where it is applied, or not be found there{hint}"
        )
        .into());
    }
    Ok(st)
}

/// The entry at a path taken out, and a namespace it leaves empty.
fn take(map: &mut Namespace, path: &[&str]) -> Option<Entry> {
    let (first, rest) = path.split_first()?;
    let key = first.to_string();
    if rest.is_empty() {
        return map.remove(&key);
    }
    let Some(Entry::Space(mut below)) = map.get(&key).cloned() else {
        return None;
    };
    let e = take(&mut below, rest);
    if below.is_empty() {
        map.remove(&key);
    } else {
        map.insert(key, Entry::Space(below));
    }
    e
}

fn commented(text: &str, out: &mut String) {
    if text.is_empty() {
        return;
    }
    for line in text.split('\n') {
        out.push_str(if line.is_empty() { "--" } else { "-- " });
        out.push_str(line);
        out.push('\n');
    }
}

// ---------------------------------------------------------------- outline

/// What a source holds as the store orders it, read and not compiled, so
/// that it can be written in another style (doc/design/VIEWS.md 14): a
/// word, by its path, with its clauses; a comment on its own; a blank line.
/// The code outside the clauses is the word `main`.
#[derive(Clone, Debug, PartialEq)]
pub enum Written {
    Word { path: String, clauses: Vec<Text> },
    Note(String),
    Break,
}

/// A clause as written: the `--` lines just above it, without their dashes,
/// and its text from after its word's name, `: … ;`, or `main`'s whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub comment: String,
    pub text: String,
}

/// A source's words, comments and blank lines in the order the store keeps
/// them (`build`), each word where its first clause is, with all its
/// clauses, and the code outside the clauses as `main` where it first is.
/// Read, not compiled, so a source that does not compile yet, or defines
/// the core's own words, is outlined too; and a clause defined again for
/// the same context is kept, where the store keeps the last.
pub fn outline(src: &str) -> Result<Vec<Written>> {
    let raw = read::read(src, &Symbols::standard())?;
    let lines: Vec<&str> = src.split('\n').collect();
    let mut taken = vec![false; lines.len() + 2];
    let mut covered = vec![false; lines.len() + 2];
    let mut starts: Vec<(Pos, usize)> = Vec::new();
    let mut words: Vec<(String, Vec<Text>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let spans = stage::definition_spans(&raw);
    for (name, a, b) in &spans {
        let (from, to) = (raw[*a].pos, raw[*b].pos);
        let i = *at.entry(name.to_string()).or_insert_with(|| {
            words.push((name.to_string(), Vec::new()));
            words.len() - 1
        });
        for l in from.line..=to.line {
            covered[l as usize] = true;
        }
        starts.push((from, i));
        let text = slice(&lines, from, to);
        let Some(text) = text.strip_prefix(&**name).filter(|t| t.starts_with(':')) else {
            return Err(format!("a clause of `{name}` is not written after `{name}:`").into());
        };
        let comment = comment_above(&lines, from, &mut taken);
        words[i].1.push(Text {
            comment,
            text: text.to_string(),
        });
    }
    if at.contains_key(MAIN) {
        return Err("a word `main` is defined, and the code outside the clauses is `main`".into());
    }
    // The code outside the clauses, as one clause of `main`.
    let mut outside = Vec::new();
    let mut k = 0;
    for (_, start, end) in &spans {
        outside.extend(k..*start);
        k = end + 2;
    }
    outside.extend(k..raw.len());
    let mut ls: Vec<u32> = outside.iter().map(|&i| raw[i].pos.line).collect();
    ls.sort_unstable();
    ls.dedup();
    let main_at = ls.first().copied();
    if let Some(&first) = ls.first() {
        let comment = comment_above(
            &lines,
            Pos {
                line: first,
                col: 1,
            },
            &mut taken,
        );
        for &l in &ls {
            covered[l as usize] = true;
        }
        let text = ls
            .iter()
            .map(|&l| lines[l as usize - 1])
            .collect::<Vec<_>>()
            .join("\n");
        words.push((MAIN.to_string(), vec![Text { comment, text }]));
    }
    starts.sort_by_key(|&(p, _)| (p.line, p.col));
    let paths: Vec<&str> = words.iter().map(|w| w.0.as_str()).collect();
    let order = order(&lines, &starts, main_at, &covered, &taken, &paths);
    let mut by_path: HashMap<String, Vec<Text>> = words.into_iter().collect();
    Ok(order
        .into_iter()
        .filter_map(|item| match item {
            Item::Word(p) => by_path
                .remove(&p)
                .map(|clauses| Written::Word { path: p, clauses }),
            Item::Main => by_path.remove(MAIN).map(|clauses| Written::Word {
                path: MAIN.to_string(),
                clauses,
            }),
            Item::Note(n) => Some(Written::Note(n)),
            Item::Break => Some(Written::Break),
        })
        .collect())
}

/// A source with words put in it (`march8 put`): each word's clauses where
/// the first clause of the word at its path is, that word's clauses and
/// the comments just above them taken out, or after everything if the
/// source has no word there; everything else as it was, byte for byte.
/// Gives the source and each word's path, with whether it was there. A
/// comment on its own has no word to go with, and `main`, the code outside
/// the clauses, is in pieces between them: neither is put.
pub fn put_words(src: &str, items: &[Written]) -> Result<(String, Vec<(String, bool)>)> {
    let raw = read::read(src, &Symbols::standard())?;
    let lines: Vec<&str> = src.split('\n').collect();
    let mut starts = Vec::with_capacity(lines.len() + 1);
    let mut at = 0;
    for l in &lines {
        starts.push(at);
        at += l.len() + 1;
    }
    // The byte at a line's column, counted from 1, or the line's end.
    let byte = |line: u32, col: u32| -> usize {
        let l = lines[line as usize - 1];
        starts[line as usize - 1]
            + l.char_indices()
                .nth(col as usize - 1)
                .map_or(l.len(), |(i, _)| i)
    };
    // Each clause's place: from its comment, or its name, to its `;`, or
    // the comment after it on its line.
    let mut taken = vec![false; lines.len() + 2];
    let mut places: Vec<(Rc<str>, usize, usize)> = Vec::new();
    for (name, a, b) in stage::definition_spans(&raw) {
        let (from, to) = (raw[a].pos, raw[b].pos);
        let above = comment_lines(&lines, from, &mut taken);
        let start = match above.is_empty() {
            true => byte(from.line, from.col),
            false => starts[above.start],
        };
        let mut end = byte(to.line, to.col + 1);
        let line_end = starts[to.line as usize - 1] + lines[to.line as usize - 1].len();
        if src[end..line_end].trim_start().starts_with("--") {
            end = line_end - (src[end..line_end].len() - src[end..line_end].trim_end().len());
        }
        places.push((name, start, end));
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut appended = String::new();
    let mut done: Vec<(String, bool)> = Vec::new();
    for item in items {
        let (path, clauses) = match item {
            Written::Break => continue,
            Written::Note(n) => {
                return Err(format!(
                    "the comment `-- {}` is on its own, with no word to go with: put it just \
                     above a clause",
                    n.lines().next().unwrap_or_default()
                )
                .into());
            }
            Written::Word { path, clauses } => (path, clauses),
        };
        if path == MAIN {
            return Err(
                "`main`, the code outside the clauses, is in pieces between them, \
                        and is not put"
                    .into(),
            );
        }
        if done.iter().any(|d| &d.0 == path) {
            return Err(format!("`{path}` is given twice").into());
        }
        let mut text = outlined(std::slice::from_ref(item));
        text.pop();
        let mine: Vec<&(Rc<str>, usize, usize)> = places.iter().filter(|p| &*p.0 == path).collect();
        done.push((path.clone(), !mine.is_empty()));
        let Some((first, rest)) = mine.split_first() else {
            if !clauses.is_empty() {
                appended.push_str(&text);
                appended.push('\n');
            }
            continue;
        };
        edits.push((first.1, first.2, text));
        for &&(_, start, end) in rest {
            // A clause on lines of its own goes with its lines.
            let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
            let line_end = src[end..].find('\n').map_or(src.len(), |i| end + i);
            if src[line_start..start].trim().is_empty() && src[end..line_end].trim().is_empty() {
                let past = (line_end + 1).min(src.len());
                edits.push((line_start, past, String::new()));
            } else {
                edits.push((start, end, String::new()));
            }
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = src.to_string();
    for (start, end, text) in edits {
        out.replace_range(start..end, &text);
    }
    if !appended.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        if !out.trim().is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(&appended);
    }
    outline(&out)?;
    Ok((out, done))
}

/// An outline written as March, as `Store::export` writes a store.
pub fn outlined(items: &[Written]) -> String {
    let mut out = String::new();
    for item in items {
        match item {
            Written::Break => out.push('\n'),
            Written::Note(n) => commented(n, &mut out),
            Written::Word { path, clauses } => {
                for c in clauses {
                    commented(&c.comment, &mut out);
                    if path != MAIN {
                        out.push_str(path);
                    }
                    out.push_str(&c.text);
                    out.push('\n');
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- building

/// A word as it is built: its path, whether the core defines it, its id,
/// none for the core's, and its clauses.
struct Built {
    path: Rc<str>,
    core: bool,
    id: Option<WordId>,
    clauses: Vec<Draft>,
}

/// A clause as it is built: its tokens after its name, expanded, and as
/// written (one for one); the names it applies; and its labels.
struct Draft {
    toks: Vec<Token>,
    raw: Vec<Token>,
    refs: Vec<Ref>,
    text: String,
    comment: String,
    /// Each line of its text: its line in the source, and the characters
    /// of it before the text.
    lines: Vec<(u32, usize)>,
}

/// A name applied: where among the clause's tokens, its path, and the
/// words it finds, in the order tried.
struct Ref {
    at: usize,
    path: Rc<str>,
    written: Rc<str>,
    found: Vec<Found>,
}

enum Found {
    /// A word the store builds, by its place among them.
    Word(usize),
    /// A word no source defines, a primitive or a type of march8's, by its
    /// fixed name.
    Fixed(Rc<str>),
}

/// A source read into a store: compiled, not run, so that each name its
/// clauses apply is expanded as running it would, then each clause's code
/// made and its words' identities found, the words that apply each other
/// as one group. Each word is given a new id.
pub fn build(src: &str) -> Result<Store> {
    Ok(build_named(src, None)?.0)
}

/// A source read into a store as `build` reads it, each word at a path a
/// word of `old` is at keeping that word's id: the text names words by
/// their paths, and a word's path in the store it is read into says which
/// word it is. A word whose name changed in the text, its code the same,
/// keeps its id too (STORE.md 15).
pub fn build_on(src: &str, old: &Store) -> Result<Store> {
    Ok(build_named(src, Some(old))?.0)
}

/// A store built, and the core's words by their identities, which the
/// store does not keep.
fn build_named(src: &str, old: Option<&Store>) -> Result<(Store, HashMap<Identity, String>)> {
    let mut s = Session::new();
    s.compile(src)?;
    let symbols = Symbols::standard();
    let raw = read::read(src, &symbols)?;
    let user = s.stage.expanded_source(&raw, false)?;
    let core = s
        .stage
        .expanded_source(&read::read(CORE, &symbols)?, true)?;
    // Expanding makes a name its path and keeps every token in its place.
    if raw.len() != user.len() {
        return Err("a source expanded to more tokens than it has".into());
    }

    // Each source's definitions, each word's in order.
    let mut words: Vec<Built> = Vec::new();
    let mut at: HashMap<Rc<str>, usize> = HashMap::new();
    let mut defs: Vec<Vec<(usize, usize, bool)>> = Vec::new();
    for (toks, is_core) in [(&core, true), (&user, false)] {
        for (name, start, end) in stage::definition_spans(toks) {
            let path = s.stage.defined_path(&name, is_core);
            let i = *at.entry(path.clone()).or_insert_with(|| {
                words.push(Built {
                    path: path.clone(),
                    core: is_core,
                    id: None,
                    clauses: Vec::new(),
                });
                defs.push(Vec::new());
                words.len() - 1
            });
            defs[i].push((start, end, is_core));
        }
    }
    if at.contains_key(MAIN) {
        return Err("a word `main` is defined, and the code outside the clauses is `main`".into());
    }

    // The labels: each clause's text and comment, and the order.
    let lines: Vec<&str> = src.split('\n').collect();
    let mut taken = vec![false; lines.len() + 2];
    let mut covered = vec![false; lines.len() + 2];
    let mut starts: Vec<(Pos, usize)> = Vec::new();

    // Each word's clauses as the stage keeps them, in the order tried: a
    // clause defined again with the same context replaces the first, so
    // only the last of them is kept. A word with no clauses, a type, keeps
    // each definition.
    for (i, w) in words.iter_mut().enumerate() {
        let places = s.stage.clause_places(&w.path);
        let toks = if w.core { &core } else { &user };
        let chosen: Vec<(usize, usize)> = if places.is_empty() {
            defs[i].iter().map(|&(a, b, _)| (a, b)).collect()
        } else {
            places
                .iter()
                .filter_map(|p| {
                    defs[i]
                        .iter()
                        .find(|&&(a, _, _)| toks[a].pos == *p)
                        .map(|&(a, b, _)| (a, b))
                })
                .collect()
        };
        for (a, b) in chosen {
            let (text, comment, at) = if w.core {
                (String::new(), String::new(), Vec::new())
            } else {
                let (from, to) = (toks[a].pos, toks[b].pos);
                for l in from.line..=to.line {
                    covered[l as usize] = true;
                }
                starts.push((from, i));
                let at = (from.line..=to.line)
                    .map(|l| {
                        (
                            l,
                            if l == from.line {
                                from.col as usize - 1
                            } else {
                                0
                            },
                        )
                    })
                    .collect();
                (
                    slice(&lines, from, to),
                    comment_above(&lines, from, &mut taken),
                    at,
                )
            };
            w.clauses.push(Draft {
                toks: toks[a + 1..=b + 1].to_vec(),
                raw: if w.core {
                    Vec::new()
                } else {
                    raw[a + 1..=b + 1].to_vec()
                },
                refs: Vec::new(),
                text,
                comment,
                lines: at,
            });
        }
    }

    // The code outside the clauses, as one clause of `main`.
    let spans = stage::definition_spans(&user);
    let mut outside = Vec::new();
    let mut k = 0;
    for (_, start, end) in &spans {
        outside.extend(k..*start);
        k = end + 2;
    }
    outside.extend(k..user.len());
    let main_at = if outside.is_empty() {
        None
    } else {
        let toks: Vec<Token> = outside.iter().map(|&i| user[i].clone()).collect();
        let mut ls: Vec<u32> = toks.iter().map(|t| t.pos.line).collect();
        ls.sort_unstable();
        ls.dedup();
        let first = Pos {
            line: ls[0],
            col: 1,
        };
        let comment = comment_above(&lines, first, &mut taken);
        for &l in &ls {
            covered[l as usize] = true;
        }
        let text = ls
            .iter()
            .map(|&l| lines[l as usize - 1])
            .collect::<Vec<_>>()
            .join("\n");
        let path: Rc<str> = MAIN.into();
        at.insert(path.clone(), words.len());
        words.push(Built {
            path,
            core: false,
            id: None,
            clauses: vec![Draft {
                toks,
                raw: outside.iter().map(|&i| raw[i].clone()).collect(),
                refs: Vec::new(),
                text,
                comment,
                lines: ls.iter().map(|&l| (l, 0)).collect(),
            }],
        });
        Some(ls[0])
    };

    // The names each clause applies, and the words each finds.
    for w in &mut words {
        for c in &mut w.clauses {
            for i in 0..c.toks.len() {
                if !stage::applies_word(&c.toks, i) {
                    continue;
                }
                let Tok::Name(path) = &c.toks[i].tok else {
                    continue;
                };
                let found = s
                    .stage
                    .found_words(path)
                    .into_iter()
                    .map(|p| match at.get(&p) {
                        Some(&j) => Found::Word(j),
                        None => Found::Fixed(p),
                    })
                    .collect();
                let written = match c.raw.get(i).map(|t| &t.tok) {
                    Some(Tok::Name(n)) => n.clone(),
                    _ => path.clone(),
                };
                c.refs.push(Ref {
                    at: i,
                    path: path.clone(),
                    written,
                    found,
                });
            }
        }
    }

    // Identities, callees first, each group of words that apply each other
    // as one.
    let mut objects = Objects::new();
    let mut thrown = Objects::new();
    let mut ids: Vec<Option<Identity>> = vec![None; words.len()];
    let mut codes: Vec<Vec<Identity>> = vec![Vec::new(); words.len()];
    for group in groups(&words) {
        let core_group = words[group[0]].core;
        let objs = if core_group {
            &mut thrown
        } else {
            &mut objects
        };
        let cyclic = group.len() > 1 || refers_to(&words[group[0]], group[0]);
        if !cyclic {
            let i = group[0];
            let refer = |j: usize| hex_ref(ids[j].expect("callees first"));
            let cs: Vec<Identity> = words[i]
                .clauses
                .iter()
                .map(|c| objs.insert(clause_bytes(&code_text(c, &refer))))
                .collect();
            let mut b = b"march8/word/v1\n".to_vec();
            cs.iter().for_each(|c| b.extend(c));
            ids[i] = Some(objs.insert(b));
            codes[i] = cs;
            continue;
        }
        // Each member's code with the group's own references alike, to
        // order them by what they say, not by their names.
        let members: HashSet<usize> = group.iter().copied().collect();
        let mut keyed: Vec<(Identity, Rc<str>, usize)> = group
            .iter()
            .map(|&i| {
                let refer = |j: usize| match members.contains(&j) {
                    true => "^?".to_string(),
                    false => hex_ref(ids[j].expect("callees first")),
                };
                let mut h = Sha256::new();
                for c in &words[i].clauses {
                    Digest::update(&mut h, code_text(c, &refer).as_bytes());
                    Digest::update(&mut h, b"\n");
                }
                (h.finalize().into(), words[i].path.clone(), i)
            })
            .collect();
        keyed.sort();
        let index: HashMap<usize, usize> = keyed
            .iter()
            .enumerate()
            .map(|(k, &(_, _, i))| (i, k))
            .collect();
        let mut g = b"march8/group/v1\n".to_vec();
        for &(_, _, i) in &keyed {
            let refer = |j: usize| match index.get(&j) {
                Some(k) => format!("^{k}"),
                None => hex_ref(ids[j].expect("callees first")),
            };
            let cs: Vec<Identity> = words[i]
                .clauses
                .iter()
                .map(|c| objs.insert(clause_bytes(&code_text(c, &refer))))
                .collect();
            g.extend((cs.len() as u64).to_le_bytes());
            cs.iter().for_each(|c| g.extend(c));
            codes[i] = cs;
        }
        let gid = objs.insert(g);
        for (k, &(_, _, i)) in keyed.iter().enumerate() {
            let mut b = b"march8/member/v1\n".to_vec();
            b.extend(gid);
            b.extend((k as u64).to_le_bytes());
            ids[i] = Some(objs.insert(b));
        }
    }

    // Each word of the source's its id (STORE.md 15): the one the word at
    // its path has in the store it is read into; else, a word at a path
    // new to that store, the id of one gone from it with the same code,
    // renamed in the text, the nearest in the order if several are; else a
    // new one.
    for w in words.iter_mut().filter(|w| !w.core) {
        w.id = old.and_then(|st| match st.get(&w.path) {
            Some(Entry::Word(was)) => was.id,
            _ => None,
        });
    }
    if let Some(st) = old {
        let here: HashSet<&str> = words.iter().map(|w| &*w.path).collect();
        let before: Vec<String> = match st.root.get(&ORDER.to_string()) {
            Some(Entry::Order(items)) => items
                .iter()
                .filter_map(|i| match i {
                    Item::Word(p) => Some(p.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut gone: Vec<(usize, Identity, WordId)> = st
            .words()
            .into_iter()
            .filter(|(p, _)| !here.contains(p.as_str()))
            .filter_map(|(p, w)| {
                let place = before.iter().position(|q| *q == p).unwrap_or(usize::MAX);
                Some((place, w.code, w.id?))
            })
            .collect();
        // The source's words in the order first defined.
        let mut first = starts.clone();
        first.sort_by_key(|&(p, _)| (p.line, p.col));
        let mut now: Vec<usize> = Vec::new();
        for (_, i) in first {
            if !now.contains(&i) {
                now.push(i);
            }
        }
        for (place, &i) in now.iter().enumerate() {
            if words[i].id.is_some() {
                continue;
            }
            let code = ids[i].expect("every word");
            let near = gone
                .iter()
                .enumerate()
                .filter(|(_, g)| g.1 == code)
                .min_by_key(|(_, g)| g.0.abs_diff(place))
                .map(|(k, _)| k);
            if let Some(k) = near {
                words[i].id = Some(gone.remove(k).2);
            }
        }
    }
    for w in words.iter_mut().filter(|w| !w.core && w.id.is_none()) {
        w.id = Some(new_word_id());
    }

    // The root: each word of the source at its path, its order, and the
    // core's identity.
    let mut root = Namespace::new();
    let mut core_id = Sha256::new();
    let mut core_words: Vec<(&str, Identity)> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let id = ids[i].expect("every word");
        if w.core {
            core_words.push((&w.path, id));
            continue;
        }
        let head = (*w.path != *MAIN).then_some(&*w.path);
        let clauses = w
            .clauses
            .iter()
            .zip(&codes[i])
            .map(|(c, &code)| {
                let (text, refs) = labelled(c, &words, head)?;
                Ok(Clause {
                    code,
                    text,
                    comment: c.comment.clone(),
                    refs,
                })
            })
            .collect::<Result<_>>()?;
        put(
            &mut root,
            &w.path.split('.').collect::<Vec<_>>(),
            Entry::Word(Word {
                id: w.id,
                code: id,
                clauses,
            }),
        )?;
    }
    core_words.sort();
    let core_names = core_words
        .iter()
        .map(|&(p, id)| (id, p.to_string()))
        .collect();
    for (p, id) in core_words {
        Digest::update(&mut core_id, p.as_bytes());
        Digest::update(&mut core_id, id);
    }
    root.insert(CORE_ID.into(), Entry::Id(core_id.finalize().into()));
    starts.sort_by_key(|&(p, _)| (p.line, p.col));
    let paths: Vec<&str> = words.iter().map(|w| &*w.path).collect();
    let order = order(&lines, &starts, main_at, &covered, &taken, &paths);
    root.insert(ORDER.into(), Entry::Order(order));
    Ok((
        Store {
            root,
            objects,
            head: None,
        },
        core_names,
    ))
}

/// A clause's text from after its word's name, `head`, with the name of
/// each of the store's words it applies taken out; and each name it
/// applies, as its labels keep it (STORE.md 14).
fn labelled(c: &Draft, words: &[Built], head: Option<&str>) -> Result<(String, Vec<Applied>)> {
    let own = head.map_or("", namespace_of);
    let chars: Vec<char> = c.text.chars().collect();
    let skip = match head {
        Some(h) => {
            let named = format!("{h}:");
            if !c.text.starts_with(&named) {
                return Err(format!("a clause of `{h}` is not written after `{named}`").into());
            }
            h.chars().count()
        }
        None => 0,
    };
    // A place in the source as a place in the text, in characters.
    let lens: Vec<usize> = c.text.split('\n').map(|l| l.chars().count() + 1).collect();
    let place = |p: Pos| -> Option<usize> {
        let k = c.lines.iter().position(|&(l, _)| l == p.line)?;
        let col = (p.col as usize).checked_sub(1 + c.lines[k].1)?;
        Some(lens[..k].iter().sum::<usize>() + col)
    };
    let mut out: Vec<(usize, usize, Option<String>)> = Vec::new();
    let mut refs = Vec::new();
    for r in &c.refs {
        let (path, word) = match r.found.first() {
            Some(Found::Word(j)) if !words[*j].core => (Some(&*words[*j].path), words[*j].id),
            _ => (None, None),
        };
        let written: Vec<char> = r.written.chars().collect();
        let at = c
            .raw
            .get(r.at)
            .and_then(|t| place(t.pos))
            .filter(|&a| a >= skip && chars.get(a..a + written.len()) == Some(&written[..]))
            .filter(|&a| out.last().is_none_or(|&(b, n, _)| b + n <= a));
        let less = path.and_then(|p| {
            let w = &*r.written;
            let less = &p[..p.len().saturating_sub(w.len())];
            (p.ends_with(w) && (less.is_empty() || less.ends_with('.')))
                .then(|| (less != own).then(|| less.to_string()))
        });
        match (at, less) {
            (Some(a), Some(less)) => {
                out.push((a, written.len(), less));
                refs.push(Applied::Word {
                    at: 0,
                    less: None,
                    word,
                });
            }
            _ => refs.push(Applied::Written(r.written.to_string())),
        }
    }
    // The text without them, and where each was, in bytes.
    let mut text = String::new();
    let mut places = Vec::new();
    let mut k = skip;
    for &(a, n, _) in &out {
        text.extend(&chars[k..a]);
        places.push(text.len());
        k = a + n;
    }
    text.extend(&chars[k..]);
    let mut taken = out.into_iter().zip(places);
    for r in &mut refs {
        if let Applied::Word { at, less, .. } = r {
            let ((_, _, l), p) = taken.next().expect("one place each");
            (*at, *less) = (p, l);
        }
    }
    Ok((text, refs))
}

/// A path's namespace, as written before its last part: `math.` for
/// `math.sq`, nothing for `sq`.
fn namespace_of(path: &str) -> &str {
    path.rfind('.').map_or("", |i| &path[..=i])
}

/// Whether one of a word's clauses applies the word at `i`.
fn refers_to(w: &Built, i: usize) -> bool {
    w.clauses
        .iter()
        .flat_map(|c| &c.refs)
        .flat_map(|r| &r.found)
        .any(|f| matches!(f, Found::Word(j) if *j == i))
}

/// The groups of words that apply each other, callees first: Tarjan's
/// strongly connected components, which come out each after those it
/// reaches.
fn groups(words: &[Built]) -> Vec<Vec<usize>> {
    struct T<'a> {
        words: &'a [Built],
        index: Vec<Option<usize>>,
        low: Vec<usize>,
        on: Vec<bool>,
        stack: Vec<usize>,
        next: usize,
        out: Vec<Vec<usize>>,
    }
    fn visit(t: &mut T, v: usize) {
        t.index[v] = Some(t.next);
        t.low[v] = t.next;
        t.next += 1;
        t.stack.push(v);
        t.on[v] = true;
        let edges: Vec<usize> = t.words[v]
            .clauses
            .iter()
            .flat_map(|c| &c.refs)
            .flat_map(|r| &r.found)
            .filter_map(|f| match f {
                Found::Word(j) => Some(*j),
                Found::Fixed(_) => None,
            })
            .collect();
        for w in edges {
            match t.index[w] {
                None => {
                    visit(t, w);
                    t.low[v] = t.low[v].min(t.low[w]);
                }
                Some(iw) if t.on[w] => t.low[v] = t.low[v].min(iw),
                _ => {}
            }
        }
        if Some(t.low[v]) == t.index[v] {
            let mut group = Vec::new();
            loop {
                let w = t.stack.pop().expect("on the stack");
                t.on[w] = false;
                group.push(w);
                if w == v {
                    break;
                }
            }
            t.out.push(group);
        }
    }
    let n = words.len();
    let mut t = T {
        words,
        index: vec![None; n],
        low: vec![0; n],
        on: vec![false; n],
        stack: Vec::new(),
        next: 0,
        out: Vec::new(),
    };
    for v in 0..n {
        if t.index[v].is_none() {
            visit(&mut t, v);
        }
    }
    t.out
}

fn hex_ref(id: Identity) -> String {
    let mut s = String::with_capacity(65);
    s.push('#');
    for b in id {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn clause_bytes(code: &str) -> Vec<u8> {
    let mut b = b"march8/clause/v1\n".to_vec();
    b.extend(code.as_bytes());
    b
}

/// A clause's code: its Low Stack, on one line, each name it applies
/// written as the words it finds, `@{#… =core.dup}`: a word the store
/// builds by `refer`, one of march8's own by `=` and its path, and a name
/// that finds none by `?` and its path.
fn code_text(c: &Draft, refer: &dyn Fn(usize) -> String) -> String {
    let mut toks = c.toks.clone();
    for r in &c.refs {
        let items: Vec<String> = if r.found.is_empty() {
            vec![format!("?{}", r.path)]
        } else {
            r.found
                .iter()
                .map(|f| match f {
                    Found::Word(j) => refer(*j),
                    Found::Fixed(p) => format!("={p}"),
                })
                .collect()
        };
        toks[r.at].tok = Tok::Name(format!("@{{{}}}", items.join(" ")).into());
    }
    flat(&mut toks);
    read::lower(&toks)
}

fn flat(toks: &mut [Token]) {
    for t in toks {
        t.pos = Pos { line: 1, col: 1 };
    }
}

/// The text from one place to another, both included, and a comment after
/// the last on its line.
fn slice(lines: &[&str], from: Pos, to: Pos) -> String {
    let mut out = Vec::new();
    for l in from.line..=to.line {
        let line = lines[l as usize - 1];
        let start = if l == from.line {
            from.col as usize - 1
        } else {
            0
        };
        let text: String = if l == to.line {
            let end: String = line.chars().take(to.col as usize).collect();
            let rest: String = line.chars().skip(to.col as usize).collect();
            let rest = if rest.trim_start().starts_with("--") {
                rest
            } else {
                String::new()
            };
            end.chars().skip(start).collect::<String>() + rest.trim_end()
        } else {
            line.chars().skip(start).collect()
        };
        out.push(text);
    }
    out.join("\n")
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("--")
}

fn uncommented(line: &str) -> String {
    let t = line.trim_start().trim_start_matches("--");
    t.strip_prefix(' ').unwrap_or(t).trim_end().to_string()
}

/// The `--` lines just above a place first on its line, taken as its
/// comment.
fn comment_above(lines: &[&str], at: Pos, taken: &mut [bool]) -> String {
    lines[comment_lines(lines, at, taken)]
        .iter()
        .map(|l| uncommented(l))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Where the `--` lines just above a place first on its line are, counted
/// from 0, taken; none if it is not first on its line.
fn comment_lines(lines: &[&str], at: Pos, taken: &mut [bool]) -> std::ops::Range<usize> {
    let below = at.line as usize - 1;
    let line = lines[below];
    if !line
        .chars()
        .take(at.col as usize - 1)
        .all(char::is_whitespace)
    {
        return below..below;
    }
    let mut top = below;
    while top > 0 && is_comment(lines[top - 1]) && !taken[top] {
        top -= 1;
    }
    for t in &mut taken[top + 1..at.line as usize] {
        *t = true;
    }
    top..below
}

/// The root's order from the source's lines: each word where its first
/// clause is, comments on their own, blank lines, and the code outside the
/// clauses where it first is.
fn order(
    lines: &[&str],
    starts: &[(Pos, usize)],
    main_at: Option<u32>,
    covered: &[bool],
    taken: &[bool],
    paths: &[&str],
) -> Vec<Item> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut note: Vec<String> = Vec::new();
    let flush = |note: &mut Vec<String>, items: &mut Vec<Item>| {
        if !note.is_empty() {
            items.push(Item::Note(note.join("\n")));
            note.clear();
        }
    };
    for l in 1..=lines.len() as u32 {
        for &(_, i) in starts.iter().filter(|(p, _)| p.line == l) {
            flush(&mut note, &mut items);
            if seen.insert(i) {
                items.push(Item::Word(paths[i].to_string()));
            }
        }
        if main_at == Some(l) {
            flush(&mut note, &mut items);
            items.push(Item::Main);
        }
        let line = lines[l as usize - 1];
        if covered[l as usize] || taken[l as usize] {
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut note, &mut items);
            if !items.is_empty() && items.last() != Some(&Item::Break) {
                items.push(Item::Break);
            }
        } else if is_comment(line) {
            note.push(uncommented(line));
        }
    }
    flush(&mut note, &mut items);
    while items.last() == Some(&Item::Break) {
        items.pop();
    }
    items
}

/// An entry put at a path, the namespaces on the way made as needed.
fn put(map: &mut Namespace, path: &[&str], entry: Entry) -> Result<()> {
    let key = path[0].to_string();
    if path.len() == 1 {
        if matches!(map.get(&key), Some(Entry::Space(_))) {
            return Err(format!("`{key}` is a namespace and a word").into());
        }
        map.insert(key, entry);
        return Ok(());
    }
    let mut below = match map.get(&key) {
        Some(Entry::Space(m)) => m.clone(),
        None => Namespace::new(),
        Some(_) => return Err(format!("`{key}` is a word and a namespace").into()),
    };
    put(&mut below, &path[1..], entry)?;
    map.insert(key, Entry::Space(below));
    Ok(())
}

// ---------------------------------------------------------------- encoding

fn put_bytes(b: &mut Vec<u8>, bytes: &[u8]) {
    b.extend((bytes.len() as u64).to_le_bytes());
    b.extend(bytes);
}

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take(&mut self, n: usize) -> std::result::Result<&[u8], DecodeError> {
        if self.0.len() < n {
            return Err(DecodeError::Malformed("a store entry cut short"));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    fn count(&mut self) -> std::result::Result<usize, DecodeError> {
        let n = u64::from_le_bytes(self.take(8)?.try_into().expect("8 bytes"));
        usize::try_from(n).map_err(|_| DecodeError::Malformed("a count too large"))
    }
    fn id(&mut self) -> std::result::Result<Identity, DecodeError> {
        Ok(self.take(32)?.try_into().expect("32 bytes"))
    }
    fn text(&mut self) -> std::result::Result<String, DecodeError> {
        let n = self.count()?;
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| DecodeError::Malformed("not UTF-8"))
    }
}

impl Identify for Entry {
    fn identify<S: Sink + ?Sized>(&self, sink: &mut S) {
        match self {
            Entry::Space(m) => m.identify(sink),
            Entry::Id(id) => write_tagged(sink, b'I', id),
            Entry::Word(w) => {
                // `U`: with ids (STORE.md 15); `V`, before, without, and so
                // still written for a word from then; `W`, before that, the
                // text as written (STORE.md 14).
                let ids = w.id.is_some()
                    || w.clauses.iter().any(|c| {
                        c.refs
                            .iter()
                            .any(|r| matches!(r, Applied::Word { word: Some(_), .. }))
                    });
                let id = |b: &mut Vec<u8>, id: &Option<WordId>| {
                    if ids {
                        match id {
                            Some(id) => {
                                b.push(1);
                                b.extend(id);
                            }
                            None => b.push(0),
                        }
                    }
                };
                let mut b = Vec::new();
                id(&mut b, &w.id);
                b.extend(w.code);
                b.extend((w.clauses.len() as u64).to_le_bytes());
                for c in &w.clauses {
                    b.extend(c.code);
                    put_bytes(&mut b, c.text.as_bytes());
                    put_bytes(&mut b, c.comment.as_bytes());
                    b.extend((c.refs.len() as u64).to_le_bytes());
                    for r in &c.refs {
                        match r {
                            Applied::Written(name) => {
                                b.push(b'w');
                                put_bytes(&mut b, name.as_bytes());
                            }
                            Applied::Word { at, less, word } => {
                                b.push(if less.is_some() { b'p' } else { b'o' });
                                b.extend((*at as u64).to_le_bytes());
                                if let Some(less) = less {
                                    put_bytes(&mut b, less.as_bytes());
                                }
                                id(&mut b, word);
                            }
                        }
                    }
                }
                write_tagged(sink, if ids { b'U' } else { b'V' }, &b);
            }
            Entry::Order(items) => {
                let mut b = (items.len() as u64).to_le_bytes().to_vec();
                for item in items {
                    let (kind, text) = match item {
                        Item::Word(p) => (b'w', p.as_str()),
                        Item::Note(n) => (b'n', n.as_str()),
                        Item::Break => (b'b', ""),
                        Item::Main => (b'm', ""),
                    };
                    b.push(kind);
                    put_bytes(&mut b, text.as_bytes());
                }
                write_tagged(sink, b'O', &b);
            }
        }
    }

    fn save_objects(&self, objects: &mut Objects) {
        if let Entry::Space(m) = self {
            m.save_objects(objects);
        }
    }
}

impl Decode for Entry {
    fn decode(
        input: &mut &[u8],
        loader: &mut Loader<'_>,
    ) -> std::result::Result<Self, DecodeError> {
        match input.first() {
            Some(b'm') => Ok(Entry::Space(Namespace::decode(input, loader)?)),
            Some(b'I') => {
                let b = read_tagged(input, b'I')?;
                Ok(Entry::Id(b.try_into().map_err(|_| {
                    DecodeError::Malformed("an identity's length")
                })?))
            }
            Some(&tag @ (b'U' | b'V' | b'W')) => {
                let mut r = Reader(read_tagged(input, tag)?);
                let word_id = |r: &mut Reader| -> std::result::Result<_, DecodeError> {
                    if tag != b'U' {
                        return Ok(None);
                    }
                    match r.take(1)?[0] {
                        0 => Ok(None),
                        1 => Ok(Some(r.take(16)?.try_into().expect("16 bytes"))),
                        _ => Err(DecodeError::Malformed("a word's id")),
                    }
                };
                let id = word_id(&mut r)?;
                let code = r.id()?;
                let n = r.count()?;
                let mut clauses = Vec::new();
                for _ in 0..n {
                    let code = r.id()?;
                    let mut text = r.text()?;
                    let comment = r.text()?;
                    let k = r.count()?;
                    let mut refs = Vec::new();
                    for _ in 0..k {
                        let kind = if tag == b'W' { b'w' } else { r.take(1)?[0] };
                        refs.push(match kind {
                            b'w' => Applied::Written(r.text()?),
                            b'p' => {
                                let at = r.count()?;
                                let less = Some(r.text()?);
                                Applied::Word {
                                    at,
                                    less,
                                    word: word_id(&mut r)?,
                                }
                            }
                            b'o' => Applied::Word {
                                at: r.count()?,
                                less: None,
                                word: word_id(&mut r)?,
                            },
                            _ => return Err(DecodeError::Malformed("a name's kind")),
                        });
                    }
                    // Before, the text as written, its word's name first, as
                    // `name:`; its names left in it.
                    if tag == b'W'
                        && let Some(first) = text.split_whitespace().next()
                        && first.len() > 1
                        && first.ends_with(':')
                    {
                        text = text[first.len() - 1..].to_string();
                    }
                    clauses.push(Clause {
                        code,
                        text,
                        comment,
                        refs,
                    });
                }
                Ok(Entry::Word(Word { id, code, clauses }))
            }
            Some(b'O') => {
                let mut r = Reader(read_tagged(input, b'O')?);
                let n = r.count()?;
                let mut items = Vec::new();
                for _ in 0..n {
                    let kind = r.take(1)?[0];
                    let text = r.text()?;
                    items.push(match kind {
                        b'w' => Item::Word(text),
                        b'n' => Item::Note(text),
                        b'b' => Item::Break,
                        b'm' => Item::Main,
                        _ => return Err(DecodeError::Malformed("an order item's kind")),
                    });
                }
                Ok(Entry::Order(items))
            }
            _ => Err(DecodeError::Malformed("a store entry's kind")),
        }
    }
}

// ---------------------------------------------------------------- reading

/// Every word a store's code can name, by its identity and by its path:
/// the store's own, and the core's, which the store does not keep but
/// records the identity of (STORE.md 6); and the store's own by their ids,
/// each with its path and its identity.
pub struct Names {
    path: HashMap<Identity, String>,
    id: HashMap<String, Identity>,
    word: HashMap<WordId, (String, Identity)>,
}

impl Names {
    /// The names of a store's words, refused if it was made with another
    /// core than this march8's.
    pub fn new(store: &Store) -> Result<Names> {
        let (core, core_names) = build_named("", None)?;
        let key = CORE_ID.to_string();
        if store.root.get(&key) != core.root.get(&key) {
            return Err("the store was made with another core than this march8's".into());
        }
        Ok(Names::with(&store.root, core_names))
    }

    fn with(root: &Namespace, core_names: HashMap<Identity, String>) -> Names {
        let mut n = Names {
            path: HashMap::new(),
            id: HashMap::new(),
            word: HashMap::new(),
        };
        let words = words_of(root);
        for (p, w) in &words {
            if let Some(id) = w.id {
                n.word.insert(id, (p.clone(), w.code));
            }
        }
        let words = words.into_iter().map(|(p, w)| (w.code, p));
        for (id, p) in core_names.into_iter().chain(words) {
            n.id.insert(p.clone(), id);
            n.path.insert(id, p);
        }
        n
    }

    /// The path a reference to `code` is put back as: the word it was
    /// written as, while that word's code is the same; else a word whose
    /// code it is, one of them where two words' code is the same.
    fn named(&self, code: &Identity, word: Option<&WordId>) -> Option<&String> {
        word.and_then(|w| self.word.get(w))
            .filter(|(_, c)| c == code)
            .map(|(p, _)| p)
            .or_else(|| self.path.get(code))
    }

    /// A clause's code, each reference put back as the path of the word
    /// its first identity names; and each reference's items with `^k`
    /// made the identity of its group's member k, and its label.
    fn code(&self, objects: &Objects, word: &str, w: &Word, c: &Clause) -> Result<Code> {
        let (code, all) = references(objects, w, c)?;
        let mut all = all.into_iter();
        let mut refs = Vec::new();
        let text = unreferenced(&code, &mut |_| {
            let items = all.next().ok_or("more references than the code had")?;
            let first = &items[0];
            let as_written = match c.refs.get(refs.len()) {
                Some(Applied::Word { word, .. }) => word.as_ref(),
                _ => None,
            };
            let path = match first.strip_prefix(['=', '?']) {
                Some(p) => p.to_string(),
                None => self
                    .named(&id_of(first)?, as_written)
                    .ok_or(format!(
                        "`{word}` applies a word as it was, a version the store no longer has"
                    ))?
                    .clone(),
            };
            let label = match c.refs.get(refs.len()) {
                Some(Applied::Written(name)) => name.clone(),
                Some(Applied::Word { less, .. }) => {
                    written(&path, less.as_deref(), word).to_string()
                }
                None => path.clone(),
            };
            refs.push((items, label, path.clone()));
            Ok(path)
        })?;
        Ok(Code { text, refs })
    }
}

/// A clause's code, and each reference in it: the words it finds, with
/// `^k` made the identity of its group's member k.
fn references(objects: &Objects, w: &Word, c: &Clause) -> Result<(String, Vec<Vec<String>>)> {
    let bytes = objects.get(&c.code).ok_or("a clause's code missing")?;
    let code = std::str::from_utf8(
        bytes
            .strip_prefix(b"march8/clause/v1\n".as_slice())
            .ok_or("not a clause's code")?,
    )?;
    // A member of a group: the group, so `^k` names its member k.
    let group = objects
        .get(&w.code)
        .and_then(|b| b.strip_prefix(b"march8/member/v1\n".as_slice()))
        .and_then(|b| b.get(..32))
        .map(<[u8]>::to_vec);
    let mut all = Vec::new();
    unreferenced(code, &mut |items: &str| {
        let items = items
            .split(' ')
            .map(|item| match item.strip_prefix('^') {
                Some(k) => {
                    let g = group.as_ref().ok_or("`^` outside a group")?;
                    let mut b = b"march8/member/v1\n".to_vec();
                    b.extend(g);
                    b.extend(k.parse::<u64>()?.to_le_bytes());
                    Ok(hex_ref(Sha256::digest(&b).into()))
                }
                None => Ok(item.to_string()),
            })
            .collect::<Result<Vec<String>>>()?;
        all.push(items);
        Ok(String::new())
    })?;
    Ok((code.to_string(), all))
}

/// A clause as it is shown: its word's path, then its text with each of
/// the store's words it applies put back by the path `paths` has for it
/// now, less what of it was not written there (STORE.md 14).
fn shown(objects: &Objects, names: &Names, word: &str, w: &Word, c: &Clause) -> String {
    let all = references(objects, w, c)
        .map(|(_, all)| all)
        .unwrap_or_default();
    let mut out = String::new();
    if word != MAIN {
        out.push_str(word);
    }
    let mut k = 0;
    for (r, items) in c
        .refs
        .iter()
        .zip(all.iter().map(Some).chain(std::iter::repeat(None)))
    {
        let Applied::Word { at, less, word: id } = r else {
            continue;
        };
        let at = (*at).min(c.text.len());
        out.push_str(c.text.get(k..at).unwrap_or_default());
        let first = items.and_then(|i| i.first()).and_then(|f| id_of(f).ok());
        match first.and_then(|code| names.named(&code, id.as_ref())) {
            Some(p) => out.push_str(written(p, less.as_deref(), word)),
            None => out.push('?'),
        }
        k = at;
    }
    out.push_str(c.text.get(k..).unwrap_or_default());
    out
}

/// How a clause of the word at `word` writes the path `path` of a word of
/// the store's it applies: by its last part if it is in the clause's own
/// namespace and was written so, else less what was not written of it.
fn written<'a>(path: &'a str, less: Option<&str>, word: &str) -> &'a str {
    let own = if word == MAIN { "" } else { namespace_of(word) };
    match less {
        None if namespace_of(path) == own => &path[own.len()..],
        None => path,
        Some(less) => path.strip_prefix(less).unwrap_or(path),
    }
}

/// A clause's code with its names put back, and each reference: its
/// items, its label, and the path put back.
struct Code {
    text: String,
    refs: Vec<(Vec<String>, String, String)>,
}

fn id_of(item: &str) -> Result<Identity> {
    let h = item
        .strip_prefix('#')
        .ok_or(format!("`{item}` in a reference"))?;
    if h.len() != 64 {
        return Err(format!("`{item}` is not an identity").into());
    }
    let mut id = [0u8; 32];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(&h[2 * i..2 * i + 2], 16)?;
    }
    Ok(id)
}

/// A name written as a symbol, quoted if it would not read as one.
fn symbol(name: &str, out: &mut String) {
    let none = Symbols::parse("").expect("an empty table");
    if read::read_symbolic(name, &none)
        .is_ok_and(|t| t.len() == 1 && t[0].tok == Tok::Name(name.into()))
        && !name.contains('\'')
    {
        out.push_str(name);
    } else {
        read::quote(name, out);
    }
}

/// Code with each reference, `'@{…}'` or `@{…}`, put back as the path
/// `path` gives for what it holds.
fn unreferenced(code: &str, path: &mut dyn FnMut(&str) -> Result<String>) -> Result<String> {
    let mut out = String::new();
    let mut rest = code;
    while let Some(i) = rest.find("@{") {
        let quoted = i > 0 && rest.as_bytes()[i - 1] == b'\'';
        let start = if quoted { i - 1 } else { i };
        let close = rest[i..].find('}').ok_or("a reference unclosed")? + i;
        let end = if quoted { close + 2 } else { close + 1 };
        out.push_str(&rest[..start]);
        symbol(&path(&rest[i + 2..close])?, &mut out);
        rest = &rest[end..];
    }
    out.push_str(rest);
    Ok(out)
}

/// A store's words in its order, then any the order does not name, by
/// their paths; `main` among them where the order has it.
fn in_order(store: &Store) -> Vec<(String, &Word)> {
    let mut words: HashMap<String, &Word> = store.words().into_iter().collect();
    let mut out = Vec::new();
    if let Some(Entry::Order(items)) = store.root.get(&ORDER.to_string()) {
        for item in items {
            let p = match item {
                Item::Word(p) => p.as_str(),
                Item::Main => MAIN,
                _ => continue,
            };
            if let Some(w) = words.remove(p) {
                out.push((p.to_string(), w));
            }
        }
    }
    let mut rest: Vec<_> = words.into_iter().collect();
    rest.sort_by(|a, b| a.0.cmp(&b.0));
    out.extend(rest);
    out
}

/// A store's program as Low Stack, read from its code alone, each name
/// put back from its hashes: its words' definitions, in its order, and the
/// code outside the clauses.
pub fn program(store: &Store, names: &Names) -> Result<(String, String)> {
    let (mut defs, mut main) = (String::new(), String::new());
    for (path, w) in in_order(store) {
        for c in &w.clauses {
            let code = names.code(&store.objects, &path, w, c)?.text;
            if path == MAIN {
                main.push_str(&code);
                main.push('\n');
            } else {
                symbol(&path, &mut defs);
                defs.push(' ');
                defs.push_str(&code);
                defs.push('\n');
            }
        }
    }
    Ok((defs, main))
}

/// Each name put back finds, in the session, the words its hashes pinned,
/// in the same order: so compiling by the names is compiling by the
/// hashes (STORE.md 10).
fn pinned(s: &Session, store: &Store, names: &Names) -> Result<()> {
    for (path, w) in store.words() {
        for c in &w.clauses {
            for (items, label, put) in names.code(&store.objects, &path, w, c)?.refs {
                let pins: Vec<String> = match items[0].starts_with('?') {
                    true => Vec::new(),
                    false => items,
                };
                let found: Vec<String> = s
                    .stage
                    .found_words(&put)
                    .into_iter()
                    .map(|p| match names.id.get(&*p) {
                        Some(&id) => hex_ref(id),
                        None => format!("={p}"),
                    })
                    .collect();
                if found != pins {
                    return Err(format!(
                        "`{path}` applies `{label}`, which finds other words than the \
                         store pinned it to"
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

/// Runs a store as `march8 FILE` runs a file: its words defined from
/// their code, each name put back checked to find what its hashes pin,
/// then the code outside the clauses run.
pub fn run(s: &mut Session, store: &Store) -> Result<()> {
    let names = Names::new(store)?;
    let (defs, main) = program(store, &names)?;
    let was = std::mem::replace(&mut s.symbolic, true);
    let mut go = || -> Result<()> {
        s.compile(&defs)?;
        pinned(s, store, &names)?;
        if !main.is_empty() {
            s.eval(&main)?;
        }
        Ok(())
    };
    let r = go();
    s.symbolic = was;
    r
}

// ---------------------------------------------------------------- changes

/// The core's words by their identities, which code names them by.
pub fn core_names() -> Result<HashMap<Identity, String>> {
    Ok(build_named("", None)?.1)
}

/// What changed from one root to another (STORE.md 13).
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Added(String),
    Removed(String),
    /// A word at another path, its code the same: renamed or moved.
    Renamed(String, String),
    /// A word whose own clauses changed, and its comment, if that did.
    Code(String, Vec<&'static str>),
    /// A word whose code changed only by what it applies: the change
    /// carried to it. And its comment, if that changed.
    Carried(String, Vec<&'static str>),
    /// A word whose labels changed and not its code: which.
    Labels(String, Vec<&'static str>),
    /// The order of the words.
    Order,
    /// The comments standing between words.
    Notes,
    /// Only the blank lines between words.
    Layout,
    /// The core it was made with.
    Core,
}

impl std::fmt::Display for Change {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Change::Added(p) => write!(f, "added    {p}"),
            Change::Removed(p) => write!(f, "removed  {p}"),
            Change::Renamed(a, b) => write!(f, "renamed  {a}, now {b}"),
            Change::Code(p, what) => write!(f, "code     {p}{}", also(what)),
            Change::Carried(p, what) => write!(f, "carried  {p}{}", also(what)),
            Change::Labels(p, what) => write!(f, "labels   {p}: {}", labels(what)),
            Change::Order => write!(f, "order    the words in another order"),
            Change::Notes => write!(f, "notes    the comments between words"),
            Change::Layout => write!(f, "layout   the blank lines between words"),
            Change::Core => write!(f, "core     made with another core"),
        }
    }
}

fn labels(what: &[&str]) -> String {
    let said: Vec<&str> = what
        .iter()
        .map(|w| match *w {
            "text" => "its text",
            "comment" => "its comment",
            "id" => "its id: another word by the same name",
            _ => "the names it applies, as written",
        })
        .collect();
    said.join(", ")
}

fn also(what: &[&str]) -> String {
    if what.is_empty() {
        String::new()
    } else {
        format!(", and {}", labels(what))
    }
}

/// The changes as lines, the words a change carried to gathered on lines
/// of their own, as there may be many.
pub fn report(changes: &[Change]) -> String {
    let mut out = String::new();
    let mut carried = Vec::new();
    for c in changes {
        match c {
            Change::Carried(p, what) if what.is_empty() => carried.push(p.as_str()),
            _ => out.push_str(&format!("  {c}\n")),
        }
    }
    if !carried.is_empty() {
        let n = carried.len();
        let words = if n == 1 { "word" } else { "words" };
        out.push_str(&format!("  carried  {n} {words}, by what they apply:\n"));
        let mut line = String::from("          ");
        for p in carried {
            if line.len() + p.len() > 78 {
                out.push_str(line.trim_end());
                out.push('\n');
                line = String::from("          ");
            }
            line.push_str(p);
            line.push(' ');
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// How many changes of each kind, in a line: `1 added, 2 code, 3 carried`.
pub fn summary(changes: &[Change]) -> String {
    const KINDS: [&str; 10] = [
        "added", "removed", "renamed", "code", "carried", "labels", "order", "notes", "layout",
        "core",
    ];
    let mut counts = [0; 10];
    for c in changes {
        counts[match c {
            Change::Added(_) => 0,
            Change::Removed(_) => 1,
            Change::Renamed(..) => 2,
            Change::Code(..) => 3,
            Change::Carried(..) => 4,
            Change::Labels(..) => 5,
            Change::Order => 6,
            Change::Notes => 7,
            Change::Layout => 8,
            Change::Core => 9,
        }] += 1;
    }
    let parts: Vec<String> = counts
        .iter()
        .zip(KINDS)
        .filter(|(n, _)| **n > 0)
        .map(|(n, k)| {
            if *n == 1 && KINDS[6..].contains(&k) {
                k.to_string()
            } else {
                format!("{n} {k}")
            }
        })
        .collect();
    if parts.is_empty() {
        "no change".into()
    } else {
        parts.join(", ")
    }
}

/// What changed from the root `old` to the root `new`, both reached from
/// `objects`: merkle-champ's diff of the two, namespace by namespace, each
/// word added, removed or changed read as what it means. A word removed
/// and one added with the same code were renamed or moved; a word whose
/// code changed and whose clauses, their names put back, did not, changed
/// only by what it applies.
pub fn changes(
    old: &Namespace,
    new: &Namespace,
    objects: &Objects,
    core: &HashMap<Identity, String>,
) -> Result<Vec<Change>> {
    type Words = Vec<(String, Word)>;
    #[derive(Default)]
    struct Found {
        added: Words,
        removed: Words,
        changed: Vec<(String, Word, Word)>,
        orders: Option<(Vec<Item>, Vec<Item>)>,
        core: bool,
    }
    fn all(e: &Entry, path: String, out: &mut Words) {
        match e {
            Entry::Word(w) => out.push((path, w.clone())),
            Entry::Space(m) => out.extend(
                words_of(m)
                    .into_iter()
                    .map(|(p, w)| (format!("{path}.{p}"), w.clone())),
            ),
            _ => {}
        }
    }
    fn walk(old: &Namespace, new: &Namespace, at: &str, found: &mut Found) {
        let path = |k: &String| {
            if at.is_empty() {
                k.clone()
            } else {
                format!("{at}.{k}")
            }
        };
        for change in old.diff(new) {
            match change {
                merkle_champ::Change::Added(k, e) => all(&e, path(&k), &mut found.added),
                merkle_champ::Change::Removed(k, e) => all(&e, path(&k), &mut found.removed),
                merkle_champ::Change::Changed(k, a, b) => match (a, b) {
                    (Entry::Word(a), Entry::Word(b)) => found.changed.push((path(&k), a, b)),
                    (Entry::Space(a), Entry::Space(b)) => walk(&a, &b, &path(&k), found),
                    (Entry::Order(a), Entry::Order(b)) => found.orders = Some((a, b)),
                    (Entry::Id(_), Entry::Id(_)) => found.core = true,
                    (a, b) => {
                        all(&a, path(&k), &mut found.removed);
                        all(&b, path(&k), &mut found.added);
                    }
                },
            }
        }
    }
    let mut found = Found::default();
    walk(old, new, "", &mut found);
    found.removed.sort_by(|a, b| a.0.cmp(&b.0));
    found.added.sort_by(|a, b| a.0.cmp(&b.0));
    found.changed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();

    // Renamed or moved: removed and added with the same code. And the ids
    // of a word renamed in the text, which makes a new word of it, the old
    // to the new, so that what applies it applies the same word.
    let mut renamed: HashMap<String, String> = HashMap::new();
    let mut same: HashMap<WordId, WordId> = HashMap::new();
    let mut added: Vec<Option<(String, Word)>> = found.added.into_iter().map(Some).collect();
    for (p, w) in &found.removed {
        // The same word by its id; or, read from text, where a name changed
        // makes a new word, one with the same code.
        let by_id = added.iter().position(|a| {
            a.as_ref()
                .is_some_and(|(_, b)| w.id.is_some() && b.id == w.id)
        });
        let by_code = || {
            added
                .iter()
                .position(|a| a.as_ref().is_some_and(|(_, b)| b.code == w.code))
        };
        match by_id.or_else(by_code).and_then(|i| added[i].take()) {
            Some((q, b)) => {
                if let (Some(x), Some(y)) = (w.id, b.id) {
                    same.insert(x, y);
                }
                renamed.insert(p.clone(), q.clone());
                out.push(Change::Renamed(p.clone(), q));
            }
            None => out.push(Change::Removed(p.clone())),
        }
    }
    let added: Vec<String> = added.into_iter().flatten().map(|(p, _)| p).collect();
    out.extend(added.iter().cloned().map(Change::Added));

    // Changed: in its own clauses, only by what it applies, or in its
    // labels alone. The old names put back as renamed, so a word applying
    // one renamed reads the same.
    let mut was = Names::with(old, core.clone());
    let paths = was
        .path
        .values_mut()
        .chain(was.word.values_mut().map(|(p, _)| p));
    for p in paths {
        if let Some(q) = renamed.get(p) {
            *p = q.clone();
        }
    }
    let now = Names::with(new, core.clone());
    for (p, a, b) in &found.changed {
        let mut what = Vec::new();
        let (xs, ys) = (&a.clauses, &b.clauses);
        let differs = |label: &str| -> bool {
            match label {
                "text" => xs.len() != ys.len() || xs.iter().zip(ys).any(|(x, y)| x.text != y.text),
                "comment" => {
                    xs.len() != ys.len() || xs.iter().zip(ys).any(|(x, y)| x.comment != y.comment)
                }
                _ => {
                    let as_now = |r: &Applied| match r {
                        Applied::Word { at, less, word } => Applied::Word {
                            at: *at,
                            less: less.clone(),
                            word: word.map(|w| same.get(&w).copied().unwrap_or(w)),
                        },
                        r => r.clone(),
                    };
                    xs.len() != ys.len()
                        || xs.iter().zip(ys).any(|(x, y)| {
                            x.refs.len() != y.refs.len()
                                || x.refs.iter().map(as_now).ne(y.refs.iter().cloned())
                        })
                }
            }
        };
        if a.code != b.code {
            // Its text and the names it applies change with its code; its
            // comment is its own.
            if differs("comment") {
                what.push("comment");
            }
            let put = |names: &Names, w: &Word| -> Option<Vec<String>> {
                w.clauses
                    .iter()
                    .map(|c| names.code(objects, p, w, c).ok().map(|c| c.text))
                    .collect()
            };
            let carried = put(&was, a).is_some_and(|x| Some(x) == put(&now, b));
            out.push(if carried {
                Change::Carried(p.clone(), what)
            } else {
                Change::Code(p.clone(), what)
            });
            continue;
        }
        for label in ["text", "comment", "names"] {
            if differs(label) {
                what.push(label);
            }
        }
        // Nothing else: another word by the same name; or, applying a word
        // renamed in the text, the same word by its new id, no change.
        if what.is_empty() && a.id != b.id {
            what.push("id");
        }
        if !what.is_empty() {
            out.push(Change::Labels(p.clone(), what));
        }
    }

    // The order of the words, the comments between them, blank lines.
    if let Some((a, b)) = &found.orders {
        let words = |items: &[Item]| -> Vec<String> {
            items
                .iter()
                .filter_map(|i| match i {
                    Item::Word(p) => Some(p.clone()),
                    Item::Main => Some(MAIN.to_string()),
                    _ => None,
                })
                .collect()
        };
        let gone: HashSet<&String> = found.removed.iter().map(|(p, _)| p).collect();
        let came: HashSet<&String> = added.iter().collect();
        let before: Vec<String> = words(a)
            .into_iter()
            .filter_map(|p| match renamed.get(&p) {
                Some(q) => Some(q.clone()),
                None => (!gone.contains(&p)).then_some(p),
            })
            .collect();
        let after: Vec<String> = words(b).into_iter().filter(|p| !came.contains(p)).collect();
        if before != after {
            out.push(Change::Order);
        }
        let notes = |items: &[Item]| -> Vec<Item> {
            items
                .iter()
                .filter(|i| matches!(i, Item::Note(_)))
                .cloned()
                .collect()
        };
        if notes(a) != notes(b) {
            out.push(Change::Notes);
        }
        if out.is_empty() && !found.core {
            out.push(Change::Layout);
        }
    }
    if found.core {
        out.push(Change::Core);
    }
    Ok(out)
}

// ---------------------------------------------------------------- checking

/// Each clause of a source, its code with each reference put back as the
/// path of the word its first identity names, found in the store (or among
/// the core's words), is its expanded Low Stack: the store's code says what
/// march8 compiled, and every identity in it names a word. And the program
/// so put back compiles, each name finding the words its hashes pin. The
/// count of clauses checked.
pub fn verify(src: &str) -> Result<usize> {
    let (store, core_names) = build_named(src, None)?;
    let names = Names::with(&store.root, core_names);
    let mut s = Session::new();
    s.compile(src)?;
    let symbols = Symbols::standard();
    let user = s
        .stage
        .expanded_source(&read::read(src, &symbols)?, false)?;
    let mut lowered: HashMap<Rc<str>, Vec<String>> = HashMap::new();
    for (name, start, end) in stage::definition_spans(&user) {
        let path = s.stage.defined_path(&name, false);
        let mut toks = user[start + 1..=end + 1].to_vec();
        flat(&mut toks);
        lowered.entry(path).or_default().push(read::lower(&toks));
    }
    let mut n = 0;
    for (path, w) in store.words() {
        if path == MAIN {
            continue;
        }
        let low = lowered
            .get(path.as_str())
            .ok_or(format!("no clauses of `{path}`"))?;
        for c in &w.clauses {
            let back = names.code(&store.objects, &path, w, c)?.text;
            if !low.contains(&back) {
                return Err(format!("`{path}`: {back}\n is none of\n {low:?}").into());
            }
            n += 1;
        }
    }
    let (defs, _) = program(&store, &names)?;
    let mut s = Session::new();
    s.symbolic = true;
    s.compile(&defs)?;
    pinned(&s, &store, &names)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOWER: &str = include_str!("../compiler/lower.march");

    fn word<'a>(st: &'a Store, path: &str) -> &'a Word {
        match st.get(path) {
            Some(Entry::Word(w)) => w,
            _ => panic!("no word `{path}`"),
        }
    }

    #[test]
    fn a_file_goes_in_and_comes_back_out() {
        // STORE.md 9, step 1: the export is the file, and read back it
        // makes the same root; kept in one file, it loads as it was.
        let st = build(LOWER).unwrap();
        let text = st.export(true);
        assert_eq!(text, LOWER);
        assert_eq!(build_on(&text, &st).unwrap().identity(), st.identity());
        let back = Store::from_bytes(&st.to_bytes().unwrap()).unwrap();
        assert_eq!(back.identity(), st.identity());
        assert_eq!(back.export(true), LOWER);
    }

    #[test]
    fn each_code_is_the_low_stack_march8_compiled() {
        // Every clause of lower.march, its hashes put back as the names of
        // the words they are, found in the store; the types and records,
        // which have no clauses, by each definition.
        assert_eq!(verify(LOWER).unwrap(), 385);
    }

    #[test]
    fn renaming_changes_no_code() {
        let a = build("sq: dup * ;\nquad: sq sq ;\n").unwrap();
        let b = build_on("square: dup * ;\nquad: square square ;\n", &a).unwrap();
        assert_eq!(word(&a, "quad").code, word(&b, "quad").code);
        assert_eq!(word(&a, "sq").code, word(&b, "square").code);
        assert_ne!(a.identity(), b.identity(), "the words' names differ");
        // `quad` keeps no name of `sq`'s: each is put back from the table.
        assert_eq!(word(&b, "quad").clauses[0].text, ":   ;");
        assert_eq!(
            word(&a, "quad").clauses[0].text,
            word(&b, "quad").clauses[0].text
        );
        assert!(b.export(true).contains("quad: square square ;"));
        // Renamed in the text or in the store, `square` is the word `sq`
        // was, and `quad` is as it was.
        assert_eq!(word(&a, "sq").id, word(&b, "square").id);
        assert_eq!(word(&a, "quad").clauses, word(&b, "quad").clauses);
        let c = renamed(a.clone(), "sq", "square").unwrap();
        assert_eq!(word(&a, "sq").id, word(&c, "square").id);
        assert_eq!(word(&a, "quad").clauses, word(&c, "quad").clauses);
        // Renamed and changed in one, it is a new word.
        let d = build_on("square: dup dup * * ;\nquad: square square ;\n", &a).unwrap();
        assert_ne!(word(&a, "sq").id, word(&d, "square").id);
        // Two words of the same code renamed at once: each by its place.
        let a = build("sq: dup * ;\ntri: dup * ;\ncube: dup sq * ;\n").unwrap();
        let b = build_on("square: dup * ;\nt3: dup * ;\ncube: dup square * ;\n", &a).unwrap();
        assert_eq!(word(&a, "sq").id, word(&b, "square").id);
        assert_eq!(word(&a, "tri").id, word(&b, "t3").id);
        // A word added with the code of one still there is a word of its
        // own; with the code of one gone, it takes that one's id.
        let f = build("sq: dup * ;\nquad: sq sq ;\n").unwrap();
        let e = build_on("sq: dup * ;\nquad: sq sq ;\nsq2: dup * ;\n", &f).unwrap();
        let ids: Vec<_> = f.words().into_iter().map(|(_, w)| w.id).collect();
        assert!(!ids.contains(&word(&e, "sq2").id));
        let e = build_on("sq: dup * ;\nquad: sq sq ;\nsq2: dup * ;\n", &a).unwrap();
        assert_eq!(word(&e, "sq2").id, word(&a, "tri").id);
    }

    #[test]
    fn a_change_carries_to_what_applies_it() {
        let a = build("sq: dup * ;\nquad: sq sq ;\n").unwrap();
        let b = build("sq: dup + ;\nquad: sq sq ;\n").unwrap();
        assert_ne!(word(&a, "quad").code, word(&b, "quad").code);
        assert_eq!(
            word(&a, "quad").clauses[0].text,
            word(&b, "quad").clauses[0].text
        );
    }

    #[test]
    fn words_that_apply_each_other_are_one_group() {
        let a = build("ping: 1 pong ;\npong: 2 ping ;\n").unwrap();
        // Renamed so they sort the other way, and defined in the other
        // order: each keeps its identity, which follows its code.
        let b = build("zing: 2 ping ;\nping: 1 zing ;\n").unwrap();
        assert_eq!(word(&a, "ping").code, word(&b, "ping").code);
        assert_eq!(word(&a, "pong").code, word(&b, "zing").code);
        assert_ne!(word(&a, "ping").code, word(&a, "pong").code);
        assert_eq!(verify("ping: 1 pong ;\npong: 2 ping ;\n").unwrap(), 2);
        let c = build("ping: 1 pong ;\npong: 3 ping ;\n").unwrap();
        assert_ne!(word(&a, "ping").code, word(&c, "ping").code);
    }

    #[test]
    fn a_store_runs_as_its_file_does() {
        // STORE.md 9, step 2: the words defined from their code, `main`
        // run, and the stack left as the file leaves it.
        let src = "-- Squares.\nsq: dup * ;\nquad: sq sq ;\n\n3 quad\nmath.twice: dup + ;\n10 math.twice\n";
        let mut text = Session::new();
        text.eval(src).unwrap();
        let mut stored = Session::new();
        run(&mut stored, &build(src).unwrap()).unwrap();
        assert_eq!(stored.show(), text.show());
        assert_eq!(stored.show(), "<2> 81 20");
    }

    #[test]
    fn lower_compiles_from_its_store_as_from_its_file() {
        // The code `main` compiles to, the instances it applies by their
        // content identities among it, is the same.
        let mut text = Session::new();
        let (from_text, _) = text.compile(LOWER).unwrap();
        let st = build(LOWER).unwrap();
        let names = Names::new(&st).unwrap();
        let (defs, main) = program(&st, &names).unwrap();
        let mut stored = Session::new();
        stored.symbolic = true;
        stored.compile(&defs).unwrap();
        pinned(&stored, &st, &names).unwrap();
        let (from_store, _) = stored.compile(&main).unwrap();
        assert!(!from_text.is_empty());
        assert_eq!(from_store, from_text);
    }

    #[test]
    fn a_version_the_store_no_longer_has_is_refused() {
        // `sq` changed without carrying to `quad`, which still pins the
        // `sq` it was defined with: until old versions are kept, refused.
        let mut st = build("sq: dup * ;\nquad: sq sq ;\n3 quad\n").unwrap();
        let other = build("sq: dup + ;\n").unwrap();
        let sq = st.root.get(&"sq".to_string()).cloned();
        let new = other.root.get(&"sq".to_string()).unwrap().clone();
        st.objects.extend(other.objects.clone());
        st.root.insert("sq".into(), new);
        let e = run(&mut Session::new(), &st).unwrap_err().to_string();
        assert!(e.contains("`quad` applies a word as it was"), "{e}");
        st.root.insert("sq".into(), sq.unwrap());
        assert!(run(&mut Session::new(), &st).is_ok());
    }

    #[test]
    fn a_name_that_finds_other_words_than_pinned_is_refused() {
        // `go` in `app.f` finds `app.go` and, by the import, `b.go`. The
        // import taken away without carrying, `go` finds `app.go` alone.
        let src = "b.go: < string >. drop 1 ;\napp.import#: [| b.* |] ;\n\
                   app.go: < i64 >. drop 2 ;\napp.f: go ;\n";
        let mut st = build(src).unwrap();
        assert_eq!(
            word(&st, "app.f").clauses[0].refs,
            [Applied::Word {
                at: 2,
                less: None,
                word: word(&st, "app.go").id
            }]
        );
        assert!(run(&mut Session::new(), &st).is_ok());
        let Some(Entry::Space(mut app)) = st.root.get(&"app".to_string()).cloned() else {
            panic!("no namespace `app`")
        };
        app.remove(&"import#".to_string());
        st.root.insert("app".into(), Entry::Space(app));
        let e = run(&mut Session::new(), &st).unwrap_err().to_string();
        assert!(
            e.contains("`app.f` applies `go`, which finds other words"),
            "{e}"
        );
    }

    #[test]
    fn saves_are_kept_and_each_read_back() {
        // STORE.md 13: each save its root, the save before it and when,
        // and everything it reaches kept, in one pack.
        let (a, b) = ("sq: dup * ;\n", "sq: dup * ;\nquad: sq sq ;\n");
        let mut st = build(a).unwrap();
        st.record(100);
        let mut st = build(b).unwrap().after(st);
        st.record(200);
        st.record(300);
        let st = Store::from_bytes(&st.to_bytes().unwrap()).unwrap();
        let saves = st.saves().unwrap();
        assert_eq!(
            saves.iter().map(|s| s.time).collect::<Vec<_>>(),
            [200, 100],
            "the same root saved once"
        );
        assert_eq!(st.at(numbered(&saves, 1).unwrap()).unwrap().export(true), a);
        assert_eq!(st.export(true), b);
        assert_eq!(saves[0].previous, Some(saves[1].id));
        assert!(numbered(&saves, 3).is_err());
        assert_eq!(when(1_764_747_660), "2025-12-03 07:41 UTC");
    }

    #[test]
    fn a_store_from_before_saves_loads_as_saved_once() {
        let st = build("sq: dup * ;\n").unwrap();
        let mut objects = st.objects.clone();
        let root = st.root.save(&mut objects);
        let old = Store::from_bytes(&pack::encode(&[root], &objects).unwrap()).unwrap();
        let saves = old.saves().unwrap();
        assert_eq!((saves.len(), saves[0].root, saves[0].time), (1, root, 0));
        assert_eq!(when(0), "unknown");
    }

    #[test]
    fn changes_say_what_they_mean() {
        let core = core_names().unwrap();
        let a = "sq: dup * ;\nquad: sq sq ;\n-- One.\none: 1 ;\ngone: 2 ;\n";
        let between = |x: &str, y: &str| {
            let x = build(x).unwrap();
            let y = build_on(y, &x).unwrap();
            let mut objects = x.objects.clone();
            objects.extend(y.objects.clone());
            changes(&x.root, &y.root, &objects, &core).unwrap()
        };
        use Change::*;
        // Renamed, a comment reworded, one word gone and another come: no
        // code changed, and `quad`, which applies the word renamed, not even
        // in its labels, which keep no name of the store's words.
        let b = "square: dup * ;\nquad: square square ;\n-- The one.\none: 1 ;\nnew: 3 ;\n";
        assert_eq!(
            between(a, b),
            [
                Removed("gone".into()),
                Renamed("sq".into(), "square".into()),
                Added("new".into()),
                Labels("one".into(), vec!["comment"]),
            ]
        );
        // A word's own code, and the change carried to what applies it.
        let c = a.replace("sq: dup * ;", "sq: dup dup * * ;");
        assert_eq!(
            between(a, &c),
            [Carried("quad".into(), vec![]), Code("sq".into(), vec![])]
        );
        // Words in another order; a comment between words; blank lines.
        let d = "-- One.\none: 1 ;\nsq: dup * ;\nquad: sq sq ;\ngone: 2 ;\n";
        assert_eq!(between(a, d), [Order]);
        assert_eq!(between(a, &format!("{a}\n-- The end.\n")), [Notes]);
        assert_eq!(between(a, &a.replace("quad", "\nquad")), [Layout]);
        assert_eq!(summary(&between(a, &c)), "1 code, 1 carried");
        assert_eq!(summary(&between(a, d)), "order");
    }

    #[test]
    fn renaming_a_word_changes_its_entry_alone() {
        // STORE.md 14: no clause keeps the name of a word of the store's,
        // each shown by the path the store has for it now.
        let src = "-- Squares.\nsq: dup * ;\nquad: sq sq ;\n\n3 quad\n";
        let st = build(src).unwrap();
        let new = renamed(st.clone(), "sq", "square").unwrap();
        let core = core_names().unwrap();
        let mut objects = st.objects.clone();
        objects.extend(new.objects.clone());
        let found = changes(&st.root, &new.root, &objects, &core).unwrap();
        assert_eq!(found, [Change::Renamed("sq".into(), "square".into())]);
        assert_eq!(new.export(true), src.replace("sq", "square"));
        assert!(run(&mut Session::new(), &new).is_ok());
        // Read back from its text, it is the same store.
        assert_eq!(
            build_on(&new.export(true), &new).unwrap().identity(),
            new.identity()
        );
    }

    #[test]
    fn moving_a_word_writes_each_name_from_where_it_is_applied() {
        // `sq` written by its last part in its own namespace stays so when
        // its clause moves with it; out of it, by its path.
        let src = "math.sq: dup * ;\nmath.quad: sq sq ;\nfour: 2 math.quad ;\nfour\n";
        let st = renamed(build(src).unwrap(), "math.quad", "quad").unwrap();
        assert_eq!(
            st.export(true),
            "math.sq: dup * ;\nquad: math.sq math.sq ;\nfour: 2 quad ;\nfour\n"
        );
        let st = renamed(st, "math.sq", "fmt.sq").unwrap();
        assert!(st.get("math").is_none(), "a namespace left empty goes");
        assert!(st.export(true).contains("quad: fmt.sq fmt.sq ;"));
        let st = renamed(build(src).unwrap(), "math.sq", "math.square").unwrap();
        assert!(st.export(true).contains("math.quad: square square ;"));
    }

    #[test]
    fn a_rename_that_would_change_code_is_refused() {
        let src = "math.sq: dup * ;\nmath.quad: sq sq ;\nlen: 1 ;\n3 math.quad len\n";
        let refused = |from: &str, to: &str| match renamed(build(src).unwrap(), from, to) {
            Ok(_) => panic!("`{from}` renamed `{to}`"),
            Err(e) => e.to_string(),
        };
        assert!(
            refused("math.sq", "square").contains("no word `square` in `math`"),
            "a namespace sees not the root's words"
        );
        assert!(refused("len", "length").contains("a word of the core's as well"));
        assert!(refused("len", "math.sq").contains("in the store already"));
        assert!(refused("main", "go").contains("no name to change"));
        assert!(refused("nope", "go").contains("no word `nope`"));
        assert!(refused("len", "a b").contains("not a word's name"));
    }

    #[test]
    fn a_store_from_before_names_were_taken_out_still_reads() {
        // A word kept as `W`: its text as written, its names in it.
        let st = build("sq: dup * ;\n").unwrap();
        let w = word(&st, "sq");
        let mut b = w.code.to_vec();
        b.extend(1u64.to_le_bytes());
        b.extend(w.clauses[0].code);
        put_bytes(&mut b, b"sq: dup * ;");
        put_bytes(&mut b, b"");
        b.extend(1u64.to_le_bytes());
        put_bytes(&mut b, b"dup");
        let mut old = Vec::new();
        write_tagged(&mut old, b'W', &b);
        let objects = Objects::new();
        let e = Entry::decode(&mut old.as_slice(), &mut Loader::new(&objects)).unwrap();
        let Entry::Word(back) = &e else {
            panic!("a word")
        };
        assert_eq!(back.clauses[0].text, ": dup * ;");
        assert_eq!(back.clauses[0].refs, [Applied::Written("dup".into())]);
        let mut st = st.clone();
        st.root.insert("sq".into(), e);
        assert_eq!(st.export(true), "sq: dup * ;\n");
    }

    #[test]
    fn words_with_the_same_code_keep_their_own_names() {
        // STORE.md 15: `sq` and `tri` have the same code, so the same hash;
        // `cube` applies `sq` by its id, whatever either is called.
        let src = "import#: [| math.* |] ;\nmath.sq: < i64 >. dup * ;\n\
                   math.tri: < i64 >. dup * ;\nmath.cube: < i64 >. dup sq * ;\n\n3 cube\n";
        let st = build(src).unwrap();
        assert_eq!(word(&st, "math.sq").code, word(&st, "math.tri").code);
        assert_ne!(word(&st, "math.sq").id, word(&st, "math.tri").id);
        assert_eq!(st.export(true), src);
        for (to, last) in [
            ("math.square", "square"),
            ("math.sqr", "sqr"),
            ("math.zz", "zz"),
        ] {
            let new = renamed(st.clone(), "math.sq", to).unwrap();
            let text = new.export(true);
            assert!(
                text.contains(&format!("math.cube: < i64 >. dup {last} * ;")),
                "{text}"
            );
            assert!(run(&mut Session::new(), &new).is_ok());
        }
        let t = renamed(st.clone(), "math.tri", "math.t3").unwrap();
        assert_eq!(t.export(true), src.replace("math.tri:", "math.t3:"));
        // Read back onto itself, every word keeps its id.
        assert_eq!(
            build_on(&st.export(true), &st).unwrap().identity(),
            st.identity()
        );
    }

    #[test]
    fn a_store_from_before_ids_still_reads() {
        // Its words and their references without ids, kept as `V` was:
        // names put back by the hash, and ids given when it is next saved.
        let src = "sq: dup * ;\nquad: sq sq ;\n\n3 quad\n";
        let st = build(src).unwrap();
        let mut old = st.clone();
        for (p, w) in st.words() {
            let mut w = w.clone();
            w.id = None;
            for c in &mut w.clauses {
                for r in &mut c.refs {
                    if let Applied::Word { word, .. } = r {
                        *word = None;
                    }
                }
            }
            old.root.insert(p, Entry::Word(w));
        }
        let mut v = Vec::new();
        Entry::Word(word(&old, "sq").clone()).identify(&mut v);
        assert_eq!(v[0], b'V');
        let old = Store::from_bytes(&old.to_bytes().unwrap()).unwrap();
        assert_eq!(word(&old, "quad").id, None);
        assert_eq!(old.export(true), src);
        assert!(run(&mut Session::new(), &old).is_ok());
        let new = build_on(&old.export(true), &old).unwrap();
        assert!(word(&new, "sq").id.is_some());
        assert_eq!(
            word(&new, "quad").clauses[0].refs[0],
            Applied::Word {
                at: 2,
                less: None,
                word: word(&new, "sq").id
            }
        );
    }

    #[test]
    fn a_store_made_with_another_core_is_refused() {
        let mut st = build("3 4 +\n").unwrap();
        st.root.insert(CORE_ID.into(), Entry::Id([0; 32]));
        let e = run(&mut Session::new(), &st).unwrap_err().to_string();
        assert!(e.contains("another core"), "{e}");
    }

    #[test]
    fn namespaces_comments_and_main_keep_their_places() {
        let src = "-- A file.\n\n-- Squares.\nmath.sq: dup * ; -- twice\n\n3 math.sq\ndrop\n\n-- The end.\n";
        let st = build(src).unwrap();
        assert!(matches!(st.get("math"), Some(Entry::Space(_))));
        let sq = word(&st, "math.sq");
        assert_eq!(sq.clauses[0].comment, "Squares.");
        assert_eq!(sq.clauses[0].text, ": dup * ; -- twice");
        assert_eq!(
            word(&st, MAIN).clauses[0].refs,
            [
                Applied::Word {
                    at: 2,
                    less: None,
                    word: sq.id
                },
                Applied::Written("drop".into())
            ]
        );
        assert_eq!(st.export(true), src);
        assert!(!st.export(false).contains("drop"));
        assert_eq!(
            build_on(&st.export(true), &st).unwrap().identity(),
            st.identity()
        );
        assert_eq!(verify(src).unwrap(), 1);
    }
}
