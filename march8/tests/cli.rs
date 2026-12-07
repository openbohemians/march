//! The command line: the REPL, `fmt`, `view`, `table`, and the stack shown with its types.
use march8::{Kind, Session};
use std::io::Write;
use std::process::{Command, Stdio};

/// Runs the binary with arguments and input, and returns what it printed.
fn march8(args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_march8"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_repl_runs_each_line() {
    // A line ending inside a bracket continues on the next; an error does
    // not end the session; commands start with `:`.
    let out = march8(
        &[],
        "1 2 +\n\"x\" [ dup\n concat ] .\n1 foo\n:types\n( 1 2 3 ) +' scan\n:q\n",
    );
    assert_eq!(
        out,
        "<1> 3\n<2> 3 \"xx\"\nError: 1:3: no word `foo`\ntypes shown\n\
         <3> 3 < i64 > \"xx\" < string > ( 1 3 6 ) < i64 ary >\n"
    );
}

#[test]
fn fmt_writes_symbols() {
    assert_eq!(
        march8(&["fmt"], "\\times x\\_1 \"\\times;\" -- \\leq\n"),
        "× x₁ \"\\times;\" -- ≤\n"
    );
    // A name's trailing `_` and `^` and digits, as subscript and superscript
    // digits, before its marks; not a string's, a comment's or a number's.
    assert_eq!(
        march8(
            &["fmt"],
            "dup_2 +^4 dup_2^3: file_read 1_000 \"x_1\" -- x_1\n"
        ),
        "dup₂ +⁴ dup₂³: file_read 1_000 \"x_1\" -- x_1\n"
    );
    // A block comment is written as it is, escapes aside.
    assert_eq!(
        march8(&["fmt"], "---\nx_1 \"a \\leq\n---.\nx_1\n"),
        "---\nx_1 \"a ≤\n---.\nx₁\n"
    );
    // A quoted symbol is written as it is, to its quote not doubled.
    assert_eq!(
        march8(&["fmt"], "'it''s \\times' \\times\n"),
        "'it''s \\times' ×\n"
    );
}

#[test]
fn a_formatted_file_reads_as_its_source() {
    use march8::read::read;
    use march8::symbols::Symbols;
    let symbols = Symbols::standard();
    let toks = |s: &str| -> Vec<_> {
        read(s, &symbols)
            .unwrap()
            .into_iter()
            .map(|t| t.tok)
            .collect()
    };
    let source = format!("{}\n1 2 dup_2 +^4\n", include_str!("../core/core.march"));
    let formatted = symbols.format(&source);
    assert!(formatted.contains("dup₂ +⁴"));
    assert_eq!(toks(&formatted), toks(&source));
}

#[test]
fn view_shows_the_stack_after_each_step() {
    // Each clause defined, its steps beside the types on the stack after
    // them, as a signature writes them (doc/design/VIEWS.md 4); a string or
    // a bracket one step, and a clause with no signature checked where it
    // is applied.
    let src = "hyp: < f64 f64 >. dup * swap dup * + sqrt ;\n\
               greet: < string >. \"hi, \" swap concat ;\n\
               twice: < i64 >. [ n | n n + ] . ;\n\
               cube: dup dup * * ;\n";
    assert_eq!(
        march8(&["view"], src),
        "hyp: < f64 f64 >.  < f64 f64 >\n\
         \x20 dup              < f64 f64 f64 >\n\
         \x20 *                < f64 f64 >\n\
         \x20 swap             < f64 f64 >\n\
         \x20 dup              < f64 f64 f64 >\n\
         \x20 *                < f64 f64 >\n\
         \x20 +                < f64 >\n\
         \x20 sqrt             < f64 >\n\
         ;\n\
         greet: < string >.  < string >\n\
         \x20 \"hi, \"            < string string >\n\
         \x20 swap              < string string >\n\
         \x20 concat            < string >\n\
         ;\n\
         twice: < i64 >.  < i64 >\n\
         \x20 [ n | n n + ]  < i64 quote >\n\
         \x20 .              < i64 >\n\
         ;\n\
         cube: dup dup * * ;  -- checked where applied\n"
    );
    // A clause that fails shows the stack up to the step that fails.
    assert_eq!(
        march8(&["view"], "bad: < i64 string >. swap dup * + ;\n"),
        "bad: < i64 string >.  < i64 string >\n\
         \x20 swap                < string i64 >\n\
         \x20 dup                 < string i64 i64 >\n\
         \x20 *                   < string i64 >\n\
         \x20 +                   -- fails here\n\
         ;\n"
    );
}

#[test]
fn table_shows_each_word_as_its_clauses() {
    // A row a clause, in the order chosen: by inputs, then by guards as
    // defined, the one without last; what the rows share written once
    // above, a literal taking the others' type (doc/design/VIEWS.md 5).
    let src = "sign: < i64 [ num | num 0 gt ] ? >. drop 1 ;\n\
               sign: < i64 >. drop 0 ;\n\
               sign: < i64 [ num | num 0 lt ] ? >. drop -1 ;\n\
               shown: < i64 >. show ;\n\
               shown: < nil >. drop \"\" ;\n\
               ratio: < i64 i64 [ num den | den 0 eq ] ? >. ( \"no zero\" mismatch' ) fail ;\n\
               ratio: < i64 i64 >. [ num den | num den div ] . ;\n\
               ratio: < f64 f64 >. f64/ ;\n\
               sq: < i64 >. dup * ;\n";
    assert_eq!(
        march8(&["table"], src),
        "sign: < i64 >. … < int# >.\n\
         \x20 [ num | … ]\n\
         \x20 when       then\n\
         \x20 num 0 gt   drop 1\n\
         \x20 num 0 lt   drop -1\n\
         \x20 otherwise  drop 0\n\
         shown: … < string >.\n\
         \x20 inputs   then\n\
         \x20 < i64 >  show\n\
         \x20 < nil >  drop \"\"\n\
         ratio:\n\
         \x20 [ num den | … ]\n\
         \x20 inputs       when       then             leaves\n\
         \x20 < i64 i64 >  den 0 eq   fails \"no zero\"\n\
         \x20 < i64 i64 >  otherwise  num den div      < i64 >\n\
         \x20 < f64 f64 >             f64/             < f64 >\n\
         sq: < i64 >. … < i64 >.\n\
         \x20 dup *\n"
    );
}

#[test]
fn view_shows_a_recursive_word_once() {
    // A recursive word is viewed once, not once a level.
    assert_eq!(
        march8(
            &["view"],
            "fact: < i64 [ num | num 1 le ] ? >. drop 1 ;\nfact: < i64 >. dup 1 -+ fact * ;\n"
        ),
        "fact: < i64 [ num | num 1 le ] ? >.  < i64 >\n\
         \x20 drop  < >\n\
         \x20 1     < int# >\n\
         ;\n\
         fact: < i64 >.  < i64 >\n\
         \x20 dup           < i64 i64 >\n\
         \x20 1             < i64 i64 int# >\n\
         \x20 -+            < i64 i64 >\n\
         \x20 fact          < i64 i64 >\n\
         \x20 *             < i64 >\n\
         ;\n"
    );
}

#[test]
fn serve_gives_the_views_as_json() {
    // What `march8 serve`'s page is sent: each clause's steps, each word's
    // table, and the error compiling stopped at (doc/design/VIEWS.md 6).
    let json = march8::serve::views("sq: < i64 >. dup * ;\n");
    assert!(json.contains("\"text\":\"dup\",\"stack\":[\"i64\",\"i64\"],\"mark\":null"));
    assert!(json.contains("\"head\":\"sq: < i64 >. … < i64 >.\""));
    assert!(json.ends_with("\"error\":null}"));
    // Each clause's signature as its inputs and guards, for the form, and
    // what it leaves, as its check found it (doc/design/VIEWS.md 7).
    let json = march8::serve::views("sign: < i64 [ num | num 0 gt ] ? >. drop 1 ;\n");
    assert!(json.contains(
        "\"sig\":{\"inputs\":\"i64\",\"guards\":[\"[ num | num 0 gt ] ?\"],\"labels\":[]},\
         \"leaves\":[\"int#\"]"
    ));
    // And the labels its first check gives its inputs, if it gives them
    // (doc/design/SYMBOLIC-FORTH.md 33).
    let labeled = march8::serve::views("sign: < count | i64 [ count 0 gt ] ? >. drop 1 ;\n");
    assert!(labeled.contains(
        "\"sig\":{\"inputs\":\"i64\",\"guards\":[\"[ count 0 gt ] ?\"],\"labels\":[\"count\"]}"
    ));
    // And its context, what it is chosen by, for a namespace's words by
    // context (doc/design/VIEWS.md 9): its inputs' types, and its
    // conditions, a value an input must equal and each test as written.
    assert!(
        json.contains(
            "\"context\":{\"inputs\":[\"i64\"],\"conditions\":[\"[ num | num 0 gt ] ?\"]}"
        )
    );
    let json = march8::serve::views("step: < i64 Down' >. drop drop 2 ;\nfib: < 0 >. ;\n");
    assert!(json.contains("\"context\":{\"inputs\":[\"i64\",\"sym\"],\"conditions\":[\"Down'\"]}"));
    assert!(json.contains("\"context\":{\"inputs\":[\"int#\"],\"conditions\":[\"0\"]}"));
    let json = march8::serve::views("greet: \"hi\" ;\n");
    assert!(json.contains("\"context\":null"));
    let json = march8::serve::views("sq: < i64 >. [ dup ");
    assert!(json.contains("\"error\":{\"message\":\"1:14: `[` is never closed\",\"at\":[1,14]}"));
    // Each word's namespace, and each namespace's imports and exports, the
    // root's path empty, for the words column and a namespace's page
    // (doc/design/VIEWS.md 8).
    let json = march8::serve::views(
        "math.sq: < i64 >. dup * ;\nmath.export#: [| sq |] ;\nimport#: [| math.* |] ;\ntwice: < i64 >. sq sq ;\n",
    );
    assert!(json.contains("\"name\":\"math.sq\",\"ns\":\"math\""));
    assert!(json.contains("\"name\":\"twice\",\"ns\":\"\""));
    assert!(json.contains(
        "\"spaces\":[{\"path\":\"\",\"imports\":[\"math.*\"],\"exports\":null},{\"path\":\"math\",\"imports\":null,\"exports\":[\"sq\"]}]"
    ));
    // And the core's, read only, each of its words a table, as a word of
    // the file is.
    let json = march8::serve::core();
    assert!(json.contains(
        "\"name\":\"core.over\",\"ns\":\"core\",\"head\":\"core.over: < a b >. … < a b a >.\""
    ));
    // core.march's namespaces are the core's (SYMBOLIC-FORTH.md 16).
    assert!(json.contains("\"name\":\"core.io.file.read\",\"ns\":\"core.io.file\""));
    // The page's font is march8's own, served as the page asks for it.
    let page = include_str!("../src/serve.html");
    for path in [
        "/fonts/AdwaitaMono-Regular.woff",
        "/fonts/AdwaitaMono-Bold.woff",
    ] {
        assert!(page.contains(&format!("url({path})")));
        assert!(march8::serve::font(path).is_some_and(|f| f.starts_with(b"wOFF")));
    }
    assert!(march8::serve::font("/fonts/other.woff").is_none());
}

#[test]
fn lower_writes_symbolic_forth() {
    // Every application a dot, `!` converting (doc/design/TYPES.md 2.2), and
    // a number a symbol given its kind (doc/design/SYMBOLIC-FORTH.md 6.7).
    assert_eq!(
        march8(&["lower"], "sq: dup * ;\n3 sq 2 f64!\n"),
        "sq [ dup . * . ] ;\n3 int# ! sq . 2 int# ! f64 . !\n"
    );
    // And `--symbolic` runs it.
    assert_eq!(
        march8(
            &["--symbolic", "--eval", "sq [ dup . * . ] ; 3 int# ! sq ."],
            ""
        ),
        "<1> 9\n"
    );
}

#[test]
fn the_stack_with_its_types_reads_as_march() {
    let mut s = Session::new();
    s.eval("{ \"a\" ( 1.5 ) } 2").unwrap();
    assert_eq!(
        s.show_typed(),
        "<2> { \"a\" ( 1.5 ) } < string 1 f64 vec map > 2 < i64 >"
    );
    // Text that ends inside a bracket or a string is unfinished, not wrong.
    assert_eq!(s.eval("( 1 2").unwrap_err().kind, Kind::Unfinished);
    assert_eq!(s.eval("\"abc").unwrap_err().kind, Kind::Unfinished);
}

#[test]
fn scan_gives_the_running_reductions() {
    let mut s = Session::new();
    s.eval("( 1 2 3 ) +' scan ( 1 2 3 ) -+' scan").unwrap();
    assert_eq!(s.show(), "<2> ( 1 3 6 ) ( 1 -1 -4 )");
    s.eval("( 5 6 )").unwrap();
    s.eval("+' scan").unwrap();
    assert_eq!(s.show(), "<3> ( 1 3 6 ) ( 1 -1 -4 ) ( 5 11 )");
}

#[test]
fn stdin_read_reads_standard_input() {
    // `io.stdin.read` is all of standard input, as a string.
    let out = march8(
        &["--eval", "io.stdin.read lines length"],
        "apple,3\npear,5\nfig,1\n",
    );
    assert_eq!(out, "<1> 3\n");
    let out = march8(&["--eval", "io.stdin.read words"], "one two\nthree\n");
    assert_eq!(out, "<1> ( \"one\" \"two\" \"three\" )\n");
}

#[test]
fn a_s4_file_is_low_stack() {
    // `march8 lower` writes High Stack, `.march`, as Low Stack, which a file
    // ending in `.s4` is read as, and it runs the same.
    let src = include_str!("../examples/door.march");
    let low = march8(&["lower"], src);
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("door.s4");
    std::fs::write(&path, &low).unwrap();
    let high = march8(&["examples/door.march"], "");
    assert_eq!(march8(&[path.to_str().unwrap()], ""), high);
    assert_eq!(high, "<2> Locked' Closed'\n");
    // Read as High Stack, Low Stack's names apply where a dot would.
    let path = path.with_extension("march");
    std::fs::write(&path, &low).unwrap();
    assert_ne!(march8(&[path.to_str().unwrap()], ""), high);
}

#[test]
fn fmt_writes_a_style_and_a_record_runs() {
    // `fmt --style record` writes a record, `--style code` March as the
    // store writes it, each from either; a record file runs as its source
    // (doc/design/VIEWS.md 14).
    let src = include_str!("../examples/door.march");
    let rec = march8(&["fmt", "--style", "record"], src);
    assert!(rec.starts_with("%YAML 2.0\n---\n"));
    assert!(
        rec.contains("door:\n  clauses:\n    - takes: Closed Open\n      body: drop drop Opened\n")
    );
    let code = march8(&["fmt", "--style", "code"], src);
    assert_eq!(march8(&["fmt", "--style", "code"], &rec), code);
    assert_eq!(march8(&["fmt", "--style", "record"], &code), rec);
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("door.yaml");
    std::fs::write(&path, &rec).unwrap();
    assert_eq!(
        march8(&[path.to_str().unwrap()], ""),
        "<2> Locked' Closed'\n"
    );
    assert_eq!(march8(&["fmt", "--style", "table"], src), "");
}

#[test]
fn serve_saves_a_file_and_a_store() {
    // Ctrl-S on the page: a file written as typed; a store made from the
    // text, only if it compiles, and given back written out
    // (doc/design/STORE.md 12).
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file = dir.join("saved.march");
    let file = file.to_str().unwrap();
    assert_eq!(
        march8::serve::save(file, "sq: dup * ;\n"),
        "{\"saved\":true}"
    );
    assert_eq!(std::fs::read_to_string(file).unwrap(), "sq: dup * ;\n");
    assert!(march8::serve::source(file).contains("\"text\":\"sq: dup * ;\\n\",\"store\":null"));

    let path = dir.join("saved.store");
    let _ = std::fs::remove_file(&path);
    let store = path.to_str().unwrap();
    // A store not there yet is empty, and made when first saved.
    assert!(march8::serve::source(store).contains("\"text\":\"\",\"store\":null"));
    let text = "sq: dup * ;\n\n\n3 sq\n";
    let json = march8::serve::save(store, text);
    let st = march8::store::Store::load(&path).unwrap();
    let id: String = st.identity().iter().map(|b| format!("{b:02x}")).collect();
    // Two blank lines kept as one: the store keeps words and their order.
    assert_eq!(
        json,
        format!(
            "{{\"saved\":true,\"text\":\"sq: dup * ;\\n\\n3 sq\\n\",\"store\":{{\"id\":\"{id}\",\"saves\":1}}}}"
        )
    );
    assert!(
        march8::serve::source(store)
            .contains(&format!("\"store\":{{\"id\":\"{id}\",\"saves\":1}}"))
    );
    // Text that does not compile leaves the store as it was.
    let json = march8::serve::save(store, "bad: < i64 >. \"a\" + ;\n");
    assert!(json.starts_with("{\"saved\":false,\"error\":"), "{json}");
    assert_eq!(
        march8::store::Store::load(&path).unwrap().identity(),
        st.identity()
    );
}

#[test]
fn a_store_keeps_its_saves() {
    // `store add` saves after the last save; `saves` lists them, `changes`
    // says what changed, `restore` saves an old one again, `export N`
    // writes one out (doc/design/STORE.md 13).
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let store = dir.join("saves.store");
    let _ = std::fs::remove_file(&store);
    let (a, b) = (dir.join("saves-a.march"), dir.join("saves-b.march"));
    std::fs::write(&a, "sq: dup * ;\nquad: sq sq ;\n").unwrap();
    std::fs::write(&b, "sq: dup dup * * ;\nquad: sq sq ;\ntwice: dup + ;\n").unwrap();
    let s = store.to_str().unwrap();
    for f in [&a, &b] {
        march8(&["store", "add", f.to_str().unwrap(), s], "");
    }
    assert!(march8(&["store", "restore", s, "1"], "").starts_with("save 1 saved again as save 3"));
    let saves = march8(&["store", "saves", s], "");
    let lines: Vec<&str> = saves.lines().collect();
    assert_eq!(lines.len(), 3, "{saves}");
    assert!(
        lines[0].starts_with("   3  ") && lines[0].ends_with("1 removed, 1 code, 1 carried"),
        "{saves}"
    );
    assert!(lines[1].ends_with("1 added, 1 code, 1 carried"), "{saves}");
    assert!(lines[2].ends_with("2 words"), "{saves}");
    assert_eq!(
        march8(&["store", "changes", s, "1", "2"], ""),
        "save 1 to save 2: 1 added, 1 code, 1 carried\n  added    twice\n  code     sq\n  carried  1 word, by what they apply:\n          quad\n"
    );
    assert_eq!(
        march8(&["store", "export", s, "3"], ""),
        std::fs::read_to_string(&a).unwrap()
    );
    assert_eq!(
        march8(&["store", "export", s, "2"], ""),
        std::fs::read_to_string(&b).unwrap()
    ); // Read in again, each word keeps its id by its path: the same root, so
    // no save is added (doc/design/STORE.md 15).
    let again = march8(&["store", "add", a.to_str().unwrap(), s], "");
    assert!(again.trim_end().ends_with("save 3"), "{again}");
}

#[test]
fn a_word_taken_out_and_put_back() {
    // `fmt --word` gives one word, as code or a record; `put` puts words
    // back in a file, or a store, saved, in place of those at their paths.
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file = dir.join("put.march");
    let src = "-- squares\nsq: < i64 >. dup * ;\nquad: < i64 >. sq sq ;\n\n3 quad\n";
    std::fs::write(&file, src).unwrap();
    let f = file.to_str().unwrap();
    let rec = march8(&["fmt", "--word", "sq", "--style", "record"], src);
    assert_eq!(
        rec,
        "%YAML 2.0\n---\nsq:\n  takes: i64\n  body: dup *\n  comment: squares\n"
    );
    let edited = rec.replace("takes: i64", "names: val\n  takes: i64");
    assert_eq!(march8(&["put", f], &edited), "put sq\n");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "-- squares\nsq: < val | i64 >. dup * ;\nquad: < i64 >. sq sq ;\n\n3 quad\n"
    );
    assert_eq!(march8(&[f], ""), "<1> 81\n");
    // Into a store: a save, ids kept by path, and none if nothing changed.
    let store = dir.join("put.store");
    let _ = std::fs::remove_file(&store);
    let s = store.to_str().unwrap();
    march8(&["store", "add", f, s], "");
    let said = march8(
        &["put", s],
        "sq: < val | i64 >. dup dup * * ;\ncube: < i64 >. dup sq * ;\n",
    );
    assert!(said.starts_with("put sq, added cube: save 2, "), "{said}");
    assert_eq!(
        march8(&["store", "changes", s], ""),
        "save 1 to save 2: 1 added, 1 code, 2 carried\n  added    cube\n  code     sq, and its comment\n  carried  2 words, by what they apply:\n          main quad\n"
    );
    let again = march8(&["put", s], "sq: < val | i64 >. dup dup * * ;\n");
    assert!(again.starts_with("put sq: save 2, "), "{again}");
}

#[test]
fn a_word_renamed_in_a_store() {
    // `store rename` changes the word's name in the store's table alone;
    // the text shows it wherever it is applied (doc/design/STORE.md 14).
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let store = dir.join("rename.store");
    let _ = std::fs::remove_file(&store);
    let file = dir.join("rename.march");
    std::fs::write(&file, "sq: dup * ;\nquad: sq sq ;\n3 quad\n").unwrap();
    let s = store.to_str().unwrap();
    march8(&["store", "add", file.to_str().unwrap(), s], "");
    assert!(
        march8(&["store", "rename", s, "sq", "square"], "")
            .starts_with("renamed sq, now square: save 2")
    );
    assert_eq!(
        march8(&["store", "export", s], ""),
        "square: dup * ;\nquad: square square ;\n3 quad\n"
    );
    assert_eq!(
        march8(&["store", "changes", s], ""),
        "save 1 to save 2: 1 renamed\n  renamed  sq, now square\n"
    );
    assert_eq!(march8(&[s], ""), "<1> 81\n");
    // The page's renaming: the store's text given back, or why not.
    let json = march8::serve::rename(s, "square\nsq");
    assert!(
        json.starts_with("{\"saved\":true,\"text\":\"sq: dup * ;\\nquad: sq sq ;"),
        "{json}"
    );
    assert!(json.ends_with("\"saves\":3}}"), "{json}");
    let json = march8::serve::rename(s, "sq\nlength");
    assert!(
        json.contains("\"saved\":false") && json.contains("a word of the core's"),
        "{json}"
    );
    let file = file.to_str().unwrap();
    assert!(march8::serve::rename(file, "sq\nsquare").contains("is renamed in a store"));
}
