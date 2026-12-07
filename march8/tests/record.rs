//! Styles (doc/design/VIEWS.md 14): a program written as March, `code`, or
//! as a record, YAML 2.0 with each word a mapping of the page's columns,
//! and each read back as the other, exactly.
use march8::Session;
use march8::record::{styled, to_code};
use march8::store;

const LOWER: &str = include_str!("../compiler/lower.march");
const DOOR: &str = include_str!("../examples/door.march");
const SYLLOGISM: &str = include_str!("../examples/syllogism.march");
const SUMMARY: &str = include_str!("../examples/summary.march");
const WORDFREQ: &str = include_str!("../examples/wordfreq.march");
const NS: &str = "-- squares and cubes
import#: [| math.* |] ;

fmt.pad: < string >. \" \" swap concat ;

math.import#: [| fmt.* |] ;
math.export#: [| sq cube |] ;
math.sq: < i64 >. dup * ;
math.cube: < i64 >. dup sq * ;
math.geo.area: < i64 >. dup * ;

3 cube
";

fn code(src: &str) -> String {
    styled(src, "code", &[]).unwrap()
}

fn record(src: &str) -> String {
    styled(src, "record", &[]).unwrap()
}

/// A source's record read back is its code, and a record written again
/// is itself.
fn round_trip(src: &str) {
    let (c, r) = (code(src), record(src));
    assert!(r.starts_with("%YAML 2.0\n---\n"));
    assert_eq!(code(&r), c);
    assert_eq!(record(&r), r);
    assert_eq!(record(&c), r);
    assert_eq!(code(&c), c);
}

#[test]
fn every_source_reads_back_from_its_record() {
    for src in [march8::CORE, LOWER, DOOR, SYLLOGISM, SUMMARY, WORDFREQ, NS] {
        round_trip(src);
    }
}

#[test]
fn code_is_what_the_store_writes() {
    // The core defines the core's own words, which a store refuses; the
    // outline reads it all the same.
    for src in [LOWER, DOOR, SYLLOGISM, SUMMARY, WORDFREQ, NS] {
        assert_eq!(code(src), store::build(src).unwrap().export(true));
    }
}

#[test]
fn every_clause_of_the_sources_is_held_by_fields() {
    // None is kept whole, `text:`, as a clause the fields cannot give back
    // exactly as written would be.
    for src in [march8::CORE, LOWER, DOOR, SYLLOGISM, SUMMARY, WORDFREQ, NS] {
        let whole = |l: &str| l.trim_start().trim_start_matches("- ").starts_with("text:");
        assert!(!record(src).lines().any(whole));
    }
}

/// What a source leaves and writes, run.
fn run(src: &str) -> (String, Vec<u8>) {
    let mut s = Session::new();
    s.eval(src).unwrap();
    let out = s.take_output();
    (s.show(), out)
}

#[test]
fn a_record_runs_as_its_source() {
    for src in [DOOR, SYLLOGISM, WORDFREQ, NS] {
        assert_eq!(run(&to_code(&record(src)).unwrap()), run(src));
    }
}

const LABELS: &str = "-- A string's first k characters and the rest.
split-at: < text idx | string i64 >.
  over over < text idx text idx >.
  upto      < text idx string >.
  rot rot   < string text idx >.
  1 + from ;

-- Whether a string begins with another.
starts: < text pre | string string [ text length pre length ge ] ? >. swap over length upto eq ;
starts: < text pre | string string >. drop drop false < bool >. ;
";

#[test]
fn a_word_is_a_mapping_of_the_columns() {
    // Labels are `names`; the guard is the `context`; a body starting on
    // the line after the signature's begins with an empty line; what the
    // clauses share is said once.
    assert_eq!(
        record(LABELS),
        "%YAML 2.0
---
split-at:
  names: text idx
  takes: string i64
  body: |-

    over over < text idx text idx >.
    upto      < text idx string >.
    rot rot   < string text idx >.
    1 + from
  comment: A string's first k characters and the rest.

starts:
  names: text pre
  takes: string string
  clauses:
    - context: text length pre length ge
      body: swap over length upto eq
      comment: Whether a string begins with another.
    - leaves: bool
      body: drop drop false
"
    );
    round_trip(LABELS);
}

#[test]
fn namespaces_are_mappings_and_imports_lists() {
    let r = record(NS);
    assert!(r.contains(
        "math:
  import#: fmt.*
  export#: sq cube
  sq:
    takes: i64
    body: dup *
"
    ));
    assert!(r.contains("  geo:\n    area:\n"));
    assert!(r.ends_with("main:\n  body: 3 cube\n"));
}

#[test]
fn a_namespace_coming_back_is_written_by_paths() {
    // Its name is a key already, and a key is written once.
    let src = "a.f: 1 ;\nb.g: 2 ;\na.h: 3 ;\n";
    let r = record(src);
    assert!(r.contains("a:\n  f:\n    body: 1\nb:\n  g:\n    body: 2\na.h:\n  body: 3\n"));
    assert_eq!(code(&r), src);
}

#[test]
fn a_clause_the_fields_cannot_hold_is_kept_whole() {
    // A comment after its `;`.
    let src = "sq: dup * ; -- squared\n";
    let r = record(src);
    assert!(r.contains("sq:\n  text: |-\n    : dup * ; -- squared\n"));
    assert_eq!(code(&r), src);
}

#[test]
fn text_that_cannot_be_plain_is_a_block_or_quoted() {
    // A body starting with a bracket or a quote is a block; one starting
    // with a space is quoted.
    let src = "foo: [ 1 ] . ;\nbar: \"a: b\" ;\nbaz:  1 ;\n";
    let r = record(src);
    assert!(r.contains("foo:\n  body: |-\n    [ 1 ] .\n"));
    assert!(r.contains("bar:\n  body: |-\n    \"a: b\"\n"));
    assert!(r.contains("baz:\n  body: \" 1\"\n"));
    assert_eq!(code(&r), src);
}

fn refused(rec: &str, says: &str) {
    let e = to_code(rec).unwrap_err().to_string();
    assert!(e.contains(says), "{e}");
}

#[test]
fn what_a_record_does_not_hold_is_refused() {
    let head = "%YAML 2.0\n---\n";
    refused("%YAML 2.0\nf:\n  body: 1\n", "`---`");
    refused(&format!("{head}f:\n  body: [1, 2]\n"), "flow collections");
    refused(&format!("{head}f:\n  body: 'x'\n"), "single quotes");
    refused(&format!("{head}f:\n  body: |+\n    x\n"), "`|` and `|-`");
    refused(&format!("{head}f:\n  body: *a\n"), "anchors");
    refused(&format!("{head}f:\n\tbody: 1\n"), "tabs");
    refused(
        &format!("{head}f:\n  # why\n  body: 1\n"),
        "comment inside a word",
    );
    refused(
        &format!("{head}f:\n  body: 1\nf:\n  body: 2\n"),
        "written twice",
    );
    refused(
        &format!("{head}f:\n  body: 1\n  where: 2\n"),
        "no field `where`",
    );
    refused(
        &format!("{head}f:\n  names: n\n  body: 1\n"),
        "`takes` gives",
    );
    refused(&format!("{head}f: 1\n"), "its value its fields");
    refused(
        &format!("{head}f:\n  body: 1\n---\ng:\n  body: 2\n"),
        "one document",
    );
}

#[test]
fn comments_and_blank_lines_are_kept() {
    let src = "-- on its own\n\n-- above one\none: 1 ;\n\n-- at the end\n";
    let r = record(src);
    assert_eq!(
        r,
        "%YAML 2.0\n---\n# on its own\n\none:\n  body: 1\n  comment: above one\n\n# at the end\n"
    );
    assert_eq!(code(&r), src);
}

#[test]
fn one_word_in_a_style() {
    // `fmt --word NAME`: only that word, by its path, with all its clauses
    // and their comments, from code or a record.
    let words = |src: &str, style: &str, names: &[&str]| {
        let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        styled(src, style, &names)
    };
    assert_eq!(
        words(NS, "code", &["math.cube"]).unwrap(),
        "math.cube: < i64 >. dup sq * ;\n"
    );
    assert_eq!(
        words(NS, "record", &["math.sq"]).unwrap(),
        "%YAML 2.0\n---\nmath:\n  sq:\n    takes: i64\n    body: dup *\n"
    );
    // Several, in the source's order, from a record as from code.
    let both = words(LOWER, "code", &["upto", "part"]).unwrap();
    assert!(both.starts_with("-- A string's characters"), "{both}");
    assert!(
        both.ends_with("upto: < string i64 >. 1 swap part ;\n"),
        "{both}"
    );
    assert_eq!(
        words(&record(LOWER), "code", &["upto", "part"]).unwrap(),
        both
    );
    let e = words(NS, "code", &["math.nope"]).unwrap_err().to_string();
    assert_eq!(e, "no word `math.nope` is defined here");
}

#[test]
fn words_put_in_place() {
    // `march8 put`: each word's clauses where the first of the word at its
    // path were, its other clauses and their comments gone, a word new to
    // the source after everything; all else as it was, byte for byte.
    let src = "-- squares
sq: < i64 >. dup * ;
two: 2 ; -- a number
-- squares of f64s
sq: < f64 >. dup * ;
three: 3 ;

sq 4 two
";
    let given = "-- squares, any number
sq: < num >. dup * ;
four: 4 ;
";
    let items = store::outline(given).unwrap();
    let (out, done) = store::put_words(src, &items).unwrap();
    assert_eq!(
        out,
        "-- squares, any number
sq: < num >. dup * ;
two: 2 ; -- a number
three: 3 ;

sq 4 two

four: 4 ;
"
    );
    assert_eq!(
        done,
        [("sq".to_string(), true), ("four".to_string(), false)]
    );
    // A record is put as its code is.
    let (from_record, _) =
        store::put_words(src, &march8::record::read(&record(given)).unwrap()).unwrap();
    assert_eq!(from_record, out);
    // Put again, nothing changes.
    assert_eq!(store::put_words(&out, &items).unwrap().0, out);
    // A clause sharing its line keeps the line's other code.
    let (out, _) = store::put_words(
        "aa: 1 ; bb: 2 ; aa: 3 ;\n",
        &store::outline("aa: 9 ;").unwrap(),
    )
    .unwrap();
    assert_eq!(out, "aa: 9 ; bb: 2 ; \n");
    let refused = |given: &str| {
        store::put_words(src, &store::outline(given).unwrap())
            .unwrap_err()
            .to_string()
    };
    assert!(refused("1 2 +").starts_with("`main`, the code outside the clauses"));
    assert!(refused("-- on its own\n\nsq: dup * ;").starts_with("the comment `-- on its own`"));
}
