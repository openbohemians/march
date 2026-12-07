use march8::{Kind, Session};
use std::io::{BufRead, IsTerminal, Write};

/// Writes what the program has printed so far.
fn flush(s: &mut Session) {
    for w in s.take_warnings() {
        eprintln!("{w}");
    }
    let out = s.take_output();
    if !out.is_empty() {
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(&out);
        if out.last() != Some(&b'\n') {
            let _ = stdout.write_all(b"\n");
        }
        let _ = stdout.flush();
    }
}

/// Prints code, then each word it calls, once, by the start of its identity.
fn print_code(s: &Session, ops: Vec<march8::Op>) {
    let hex = |c: &march8::Cid| {
        c[..4]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let mut todo = vec![(None, ops)];
    let mut seen = std::collections::HashSet::new();
    while let Some((cid, ops)) = todo.pop() {
        match cid {
            None => println!("source:"),
            Some(c) => println!("{}:", hex(&c)),
        }
        for (i, op) in ops.iter().enumerate() {
            match op {
                march8::Op::Call(c) | march8::Op::Tail(c) => {
                    let what = if matches!(op, march8::Op::Call(_)) {
                        "Call"
                    } else {
                        "Tail"
                    };
                    println!("{i:4}  {what} {}", hex(c));
                    if seen.insert(*c)
                        && let Some(march8::Blob::Code(b)) = s.machine.blob(c)
                        && let Ok(callee) = march8::code::decode(b)
                    {
                        todo.push((Some(*c), callee));
                    }
                }
                _ => println!("{i:4}  {op:?}"),
            }
        }
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

const USAGE: &str =
    "usage: march8 [--fuel N] [--types] [--symbolic] [--eval SOURCE | --code SOURCE | FILE]...
       march8                 a REPL, reading lines from the terminal or stdin
       march8 fmt             rewrites `\\name` escapes as symbols, and `dup_2` and `+^4`
                              as `dup₂` and `+⁴`, stdin to stdout
       march8 fmt --style code | --style record
                              writes stdin, March or a record, as March the way the store
                              writes it, or as a record: YAML 2.0, each word a mapping of
                              its names, takes, context, leaves, body and comment;
                              --word NAME, only that word, by its path, code if no style
       march8 put FILE        puts the words in stdin, March or a record, into FILE, each
                              in place of the word at its path, or after the rest if FILE
                              has none, and FILE otherwise as it was; into a store, saved
       march8 lower           writes High Stack, `.march`, as Low Stack, `.s4`, stdin to stdout
       march8 view            shows each clause defined in stdin, with the types on the
                              stack after each step of its body
       march8 table           shows each word defined in stdin as a table of its clauses,
                              when each applies and what it does
       march8 serve FILE      serves a page at 127.0.0.1 for writing FILE, its views beside
                              it as it is typed; --port N, 8484 if not given; a FILE
                              ending in `.store` is a store, saved only when it compiles
       march8 store add FILE STORE
                              saves FILE into STORE, one file, made if it is not there: each
                              clause's code with the names it applies replaced by what they
                              find, its text and comment beside it; the saves before kept
       march8 store export STORE [N]
                              writes STORE out as text, its words in their order; as save N
                              had it, if given
       march8 store saves STORE
                              lists STORE's saves, the last first: when, the identity of what
                              each saved, and how many words it changed
       march8 store changes STORE [FROM [TO]]
                              what changed from save FROM to save TO, the last two if not
                              given: words added, removed, renamed, their code or labels
       march8 store restore STORE N
                              saves STORE as save N had it, after its last: an undo that
                              keeps everything
       march8 store rename STORE OLD NEW
                              renames the word OLD, or moves it to another namespace, NEW
                              a path; no code changes, and no clause, as each shows the
                              names of the words it applies from where they are now
       march8 store lower STORE
                              writes the program STORE compiles: Low Stack read from its
                              code, each name put back from its hashes
       march8 store check FILE
                              checks that each clause's code in FILE's store, its names put
                              back, is march8's Low Stack for it
       FILE                   High Stack, Low Stack if it ends in `.s4`, a store if it
                              ends in `.store`, or a record if its first line is
                              `%YAML 2.0`, its words defined and its `main` run
       --symbolic             reads the sources after it as Low Stack";

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("fmt") {
        args.next();
        let usage = "usage: march8 fmt [--style code | --style record] [--word NAME]...";
        let (mut style, mut words) = (None, Vec::new());
        while let Some(arg) = args.next() {
            match (arg.as_str(), args.next()) {
                ("--style", Some(s)) if s == "code" || s == "record" => style = Some(s),
                ("--word", Some(w)) => words.push(w),
                _ => return Err(usage.into()),
            }
        }
        if !words.is_empty() && style.is_none() {
            style = Some("code".to_string());
        }
        let mut source = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut source)?;
        match style.as_deref() {
            None => print!("{}", march8::symbols::Symbols::standard().format(&source)),
            Some(style) => print!("{}", march8::record::styled(&source, style, &words)?),
        }
        return Ok(());
    }
    // Words put into a file or a store in place of those at their paths.
    if args.peek().map(String::as_str) == Some("put") {
        args.next();
        let (Some(file), None) = (args.next(), args.next()) else {
            return Err("usage: march8 put FILE".into());
        };
        let mut source = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut source)?;
        let items = march8::record::outline_of(&source)?;
        let path = std::path::Path::new(&file);
        let said = |done: &[(String, bool)]| {
            done.iter()
                .map(|(p, there)| match there {
                    true => format!("put {p}"),
                    false => format!("added {p}"),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        if file.ends_with(".store") {
            let text = march8::store::Store::load(path)?.export(true);
            let (text, done) = march8::store::put_words(&text, &items)?;
            let st = march8::store::add(path, &text)?;
            let count = st.saves()?.len();
            let hex: String = st.identity().iter().map(|b| format!("{b:02x}")).collect();
            println!("{}: save {count}, {hex}", said(&done));
        } else {
            let text = std::fs::read_to_string(path)?;
            let (text, done) = march8::store::put_words(&text, &items)?;
            std::fs::write(path, text)?;
            println!("{}", said(&done));
        }
        return Ok(());
    }
    if args.peek().map(String::as_str) == Some("lower") {
        let mut source = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut source)?;
        let toks = march8::read::read(&source, &march8::symbols::Symbols::standard())?;
        println!("{}", march8::read::lower(&toks));
        return Ok(());
    }
    // A program kept as a store (doc/design/STORE.md).
    if args.peek().map(String::as_str) == Some("store") {
        args.next();
        let rest: Vec<String> = args.collect();
        let usage = "usage: march8 store add FILE STORE | export STORE [N] | saves STORE | \
                     changes STORE [FROM [TO]] | restore STORE N | rename STORE OLD NEW | lower STORE | \
                     check FILE";
        let hex = |id: [u8; 32]| id.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let load = |p: &str| march8::store::Store::load(std::path::Path::new(p));
        let number = |n: &str| -> Result<usize, Box<dyn std::error::Error>> {
            n.parse()
                .map_err(|_| format!("`{n}` is not a save's number").into())
        };
        match rest.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["add", file, store] => {
                let src = std::fs::read_to_string(file)?;
                let st = march8::store::add(std::path::Path::new(store), &src)?;
                let n = st.saves()?.len();
                println!(
                    "{} words, {}, save {n}",
                    st.words().len(),
                    hex(st.identity())
                );
            }
            ["export", store] => print!("{}", load(store)?.export(true)),
            ["export", store, n] => {
                let st = load(store)?;
                let saves = st.saves()?;
                let save = march8::store::numbered(&saves, number(n)?)?;
                print!("{}", st.at(save)?.export(true));
            }
            ["saves", store] => {
                let st = load(store)?;
                let saves = st.saves()?;
                let core = march8::store::core_names()?;
                for (i, save) in saves.iter().enumerate() {
                    let root = st.root_of(save)?;
                    let what = match saves.get(i + 1) {
                        Some(before) => {
                            let old = st.root_of(before)?;
                            let changes = march8::store::changes(&old, &root, &st.objects, &core)?;
                            march8::store::summary(&changes)
                        }
                        None => format!("{} words", march8::store::words_of(&root).len()),
                    };
                    let id = &hex(save.root)[..8];
                    let when = march8::store::when(save.time);
                    println!("{:>4}  {when:<20}  {id}  {what}", saves.len() - i);
                }
            }
            ["changes", store, ref given @ ..] if given.len() <= 2 => {
                let st = load(store)?;
                let saves = st.saves()?;
                let to = match given.get(1) {
                    Some(n) => number(n)?,
                    None => saves.len(),
                };
                let from = match given.first() {
                    Some(n) => number(n)?,
                    None => to.saturating_sub(1),
                };
                if from == 0 {
                    return Err("the store has one save: nothing to compare it with".into());
                }
                let (a, b) = (
                    march8::store::numbered(&saves, from)?,
                    march8::store::numbered(&saves, to)?,
                );
                let core = march8::store::core_names()?;
                let changes =
                    march8::store::changes(&st.root_of(a)?, &st.root_of(b)?, &st.objects, &core)?;
                println!(
                    "save {from} to save {to}: {}",
                    march8::store::summary(&changes)
                );
                print!("{}", march8::store::report(&changes));
            }
            ["rename", store, from, to] => {
                let st = march8::store::rename(std::path::Path::new(store), from, to)?;
                let count = st.saves()?.len();
                println!(
                    "renamed {from}, now {to}: save {count}, {}",
                    hex(st.identity())
                );
            }
            ["restore", store, n] => {
                let st = march8::store::restore(std::path::Path::new(store), number(n)?)?;
                let count = st.saves()?.len();
                println!(
                    "save {n} saved again as save {count}, {}",
                    hex(st.identity())
                );
            }
            ["lower", store] => {
                let st = march8::store::Store::load(std::path::Path::new(store))?;
                let names = march8::store::Names::new(&st)?;
                let (defs, main) = march8::store::program(&st, &names)?;
                print!("{defs}{main}");
            }
            ["check", file] => {
                let src = std::fs::read_to_string(file)?;
                let n = march8::store::verify(&src)?;
                println!("{n} clauses: each code is march8's Low Stack for it");
            }
            _ => return Err(usage.into()),
        }
        return Ok(());
    }
    // Each clause the source defines, the types on the stack after each
    // step of its body (doc/design/VIEWS.md 4).
    // A page for writing a file with its views beside it (doc/design/
    // VIEWS.md 6).
    if args.peek().map(String::as_str) == Some("serve") {
        args.next();
        let mut path = None;
        let mut port = 8484;
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--port" => port = args.next().ok_or("missing port")?.parse()?,
                _ => path = Some(arg),
            }
        }
        march8::serve::serve(&path.ok_or("usage: march8 serve FILE [--port N]")?, port)?;
        return Ok(());
    }
    // And each word, a table of its clauses (doc/design/VIEWS.md 5).
    if let Some(cmd @ ("view" | "table")) = args.peek().map(String::as_str) {
        let mut source = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut source)?;
        let mut s = Session::new();
        let (shown, r) = match cmd {
            "view" => s.view(&source),
            _ => s.table(&source),
        };
        print!("{shown}");
        r?;
        return Ok(());
    }
    let mut s = Session::new();
    let mut types = false;
    let mut ran = false;
    while let Some(arg) = args.next() {
        let result = match arg.as_str() {
            "--fuel" => {
                s.fuel = args.next().ok_or("missing fuel")?.parse()?;
                continue;
            }
            "--types" => {
                types = true;
                continue;
            }
            "--symbolic" => {
                s.symbolic = true;
                continue;
            }
            "--eval" => s.eval(&args.next().ok_or("missing source")?),
            // The code a piece of source compiles to, without running it,
            // and the code of the words it calls.
            "--code" => {
                let (ops, _) = s.compile(&args.next().ok_or("missing source")?)?;
                print_code(&s, ops);
                ran = true;
                continue;
            }
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            // A store runs as its file would (doc/design/STORE.md 11).
            path if path.ends_with(".store") => {
                let st = march8::store::Store::load(std::path::Path::new(path));
                let r = st.and_then(|st| march8::store::run(&mut s, &st));
                ran = true;
                flush(&mut s);
                r?;
                continue;
            }
            // A `.s4` file is Low Stack, Symbolic Forth (Thomas, 2026-10-21).
            // A record, `%YAML 2.0`, runs as the March it is
            // (doc/design/VIEWS.md 14).
            path => {
                let mut source = std::fs::read_to_string(path)?;
                if march8::record::is_record(&source) {
                    source = march8::record::to_code(&source)?;
                }
                let given = s.symbolic;
                s.symbolic = given || path.ends_with(".s4");
                let r = s.eval(&source);
                s.symbolic = given;
                r
            }
        };
        ran = true;
        flush(&mut s);
        result?;
    }
    if !ran {
        return repl(&mut s, types);
    }
    println!("{}", if types { s.show_typed() } else { s.show() });
    Ok(())
}

/// Reads lines, compiling and running each, and shows the stack after it.
/// A line ending inside a bracket or a string continues on the next.
/// Commands start with `:`, which March does not use.
fn repl(s: &mut Session, mut types: bool) -> Result<(), Box<dyn std::error::Error>> {
    let tty = std::io::stdin().is_terminal();
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    let mut pending = String::new();
    if tty {
        println!("march8. :help for commands, Ctrl-D to leave.");
    }
    loop {
        if tty {
            print!("{}", if pending.is_empty() { "> " } else { "… " });
            std::io::stdout().flush()?;
        }
        let Some(line) = lines.next() else { break };
        let line = line?;
        if pending.is_empty() {
            let command = line.trim();
            match command {
                "" => continue,
                ":quit" | ":q" => break,
                ":types" => {
                    types = !types;
                    println!("types {}", if types { "shown" } else { "hidden" });
                    continue;
                }
                ":help" => {
                    println!(
                        ":types     show or hide the stack's types\n\
                         :code SRC  the code SRC compiles to, without running it\n\
                         :view SRC  each clause SRC defines, the stack's types after each step\n\
                         :table SRC each word SRC defines, a table of its clauses\n\
                         :quit      leave"
                    );
                    continue;
                }
                c if c.starts_with(":code ") => {
                    match s.compile(&c[":code ".len()..]) {
                        Ok((ops, _)) => print_code(s, ops),
                        Err(e) => println!("Error: {e}"),
                    }
                    continue;
                }
                c if c.starts_with(":view ") || c.starts_with(":table ") => {
                    let (shown, r) = match c.split_once(' ') {
                        Some((":view", src)) => s.view(src),
                        Some((_, src)) => s.table(src),
                        None => unreachable!("a space"),
                    };
                    print!("{shown}");
                    if let Err(e) = r {
                        println!("Error: {e}");
                    }
                    continue;
                }
                c if c.starts_with(':') => {
                    println!("no command `{c}`: :help lists them");
                    continue;
                }
                _ => {}
            }
        }
        pending.push_str(&line);
        pending.push('\n');
        let r = s.eval(&pending);
        if let Err(e) = &r
            && e.kind == Kind::Unfinished
        {
            continue;
        }
        pending.clear();
        flush(s);
        match r {
            Ok(()) => println!("{}", if types { s.show_typed() } else { s.show() }),
            Err(e) => println!("Error: {e}"),
        }
    }
    if !pending.is_empty() {
        println!("Error: the input ends inside a bracket or a string");
    }
    Ok(())
}
