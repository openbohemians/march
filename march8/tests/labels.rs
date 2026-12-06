//! Names are labels (doc/design/SYMBOLIC-FORTH.md 33): a body's first check
//! may label its inputs before a `|`, one each, the deepest first. Its
//! guards see them, a body beginning with `|` uses them, and a check in the
//! body's own code may give them, checking the place holds that input, not
//! only a value of its type. Low Stack has no names: a label in a check is
//! its input's place, `b input# .`.
use march8::Session;
use march8::read::{lower, read};
use march8::symbols::Symbols;

const TEXT: &str = "part: < string i64 i64 >. slice ;
from: < string i64 >. over length part ;
upto: < string i64 >. 1 swap part ;";

fn show(src: &str) -> String {
    let mut s = Session::new();
    s.eval(TEXT).unwrap();
    match s.eval(src) {
        Ok(()) => s.show(),
        Err(e) => panic!("{src}: {e}"),
    }
}

fn error(src: &str) -> String {
    let mut s = Session::new();
    s.eval(TEXT).unwrap();
    s.eval(src).unwrap_err().to_string()
}

fn says(src: &str, msg: &str) {
    let e = error(src);
    assert!(e.contains(msg), "{src}: {e}");
}

fn lowered(src: &str) -> String {
    lower(&read(src, &Symbols::standard()).unwrap())
}

#[test]
fn labels_are_not_in_low_stack() {
    // Dropped from the first check; a check's label is its input's place.
    assert_eq!(
        lowered("split-at: < text idx | string i64 >. over over < text idx string >. drop ;"),
        "split-at [ [ string . i64 . ] sig# ! . over . over . \
         [ b input# . a input# . string . ] sig# ! . drop . ] ;"
    );
    // A guard after the types is given them, as a bracket naming its inputs.
    assert_eq!(
        lowered("starts: < text pre | string string [ text length pre length ge ] ? >. drop ;"),
        "starts [ [ string . string . [ b var# . length . a var# . length . ge . ] ? ] \
         sig# ! . drop . ] ;"
    );
    // A body beginning with `|` is wrapped, its last check left out.
    assert_eq!(
        lowered("all: < text lo hi | string i64 i64 >. | text length hi + < i64 >. ;"),
        "all [ [ string . i64 . i64 . ] sig# ! . [ c var# . length . a var# . + . ] . \
         [ i64 . ] sig# ! . ] ;"
    );
}

#[test]
fn a_check_gives_labels() {
    let split = "split-at: < text idx | string i64 >.
      over over < text idx text idx >.
      upto      < text idx string >.
      rot rot   < string text idx >.
      1 + from ;";
    assert_eq!(
        show(&format!("{split} \"hello world\" 5 split-at")),
        "<2> \"hello\" \" world\""
    );
    // A label follows its value through `dip`, and a value made has none.
    assert_eq!(
        show("ff: < aa bb cc | i64 i64 i64 >. [ [ 1 + ] dip ] dip < i64 bb cc >. + + ; 1 2 3 ff"),
        "<1> 7"
    );
    // Through words that only move values, `over` and `rot`.
    assert_eq!(
        show(
            "ab: < aa bb | i64 i64 >. over over < aa bb aa bb >. rot < aa aa bb bb >. \
             drop drop drop drop 0 ; 1 2 ab"
        ),
        "<1> 0"
    );
    // Each clause its own labels, a word with labels applied in another.
    assert_eq!(
        show(
            "ff: < text idx | string i64 >. < text idx >. drop drop 0 ;
             gg: < s1 s2 count | string string i64 >. drop < s1 s2 >. 7 ff < s1 i64 >. \
             drop drop 5 ; \"a\" \"b\" 1 gg"
        ),
        "<1> 5"
    );
}

#[test]
fn a_label_checks_the_place() {
    // Two of one type swapped.
    says(
        "span: < text lo hi | string i64 i64 >. swap < text lo hi >. drop drop drop 0 ;",
        "expected `lo` as the second value from the top, found `hi`",
    );
    // A value made in the body is not the input.
    says(
        "ff: < text idx | string i64 >. dup 1 + < text idx idx >. drop drop drop 0 ;",
        "expected `idx` as the first value from the top, found another i64",
    );
    // A word in a check is a type or a label: a misspelt type is an error.
    says(
        "ff: < text idx | string i64 >. < text strng >. drop drop 0 ;",
        "no word `strng`",
    );
    // A check of types alone is as it was.
    assert_eq!(
        show("ff: < text idx | string i64 >. swap < i64 string >. drop drop 0 ; \"x\" 1 ff"),
        "<1> 0"
    );
}

#[test]
fn guards_and_bodies_see_the_labels() {
    let starts = "starts: < text pre | string string [ text length pre length ge ] ? >.
        swap over length upto eq ;
      starts: < text pre | string string >. drop drop false ;";
    assert_eq!(
        show(&format!(
            "{starts} \"hello\" \"he\" starts \"he\" \"hello\" starts"
        )),
        "<2> true false"
    );
    assert_eq!(
        show("all: < text lo hi | string i64 i64 >. | text length lo + hi + ; \"abc\" 1 2 all"),
        "<1> 6"
    );
    assert_eq!(
        show(
            "all: < text lo hi | string i64 i64 >. | text length lo + hi + < i64 >. ; \
             \"abc\" 1 2 all"
        ),
        "<1> 6"
    );
}

#[test]
fn labels_refused() {
    says(
        "ff: < x idx | string i64 >. drop drop 0 ;",
        "`x` is one letter, a type variable in a check",
    );
    says(
        "ff: < string idx | string i64 >. drop drop 0 ;",
        "`string` is a type's name, and a label is not one",
    );
    says(
        "ff: < text | string i64 >. drop drop 0 ;",
        "this check gives 1 label and takes 2 inputs",
    );
    says(
        "ff: < text text | string i64 >. drop drop 0 ;",
        "`text` labels two of the inputs",
    );
    says(
        "ff: < text | string >. dup [ < text >. ] dip drop ;",
        "a check sees in the body's own code, not inside a bracket of it",
    );
    says(
        "ff: < text pre | string [ text length 0 gt ] ? string >. drop drop true ;",
        "a guard sees the labels after all the inputs' types",
    );
    says(
        "ff: < text idx | string i64 >. drop < text >. ;",
        "a body's last check says what it leaves, types",
    );
    says(
        "ff: < string >. | drop 0 ;",
        "a body's `|` comes right after its first check",
    );
    says(
        "ff: < string >. < text | string >. ;",
        "a signature labels its inputs only as a body's first check",
    );
}

#[test]
fn the_table_shows_labels_as_names() {
    let mut s = Session::new();
    let (t, r) = s.table(&format!(
        "{TEXT}
starts: < text pre | string string [ text length pre length ge ] ? >.
  swap over length upto eq ;
starts: < text pre | string string >. drop drop false ;"
    ));
    r.unwrap();
    let starts = &t[t.find("starts:").unwrap()..];
    assert!(
        starts.starts_with("starts: < string string >. … < bool >.\n  [ text pre | … ]"),
        "{t}"
    );
    assert!(
        starts.contains("text length pre length ge  swap over length upto eq"),
        "{t}"
    );
}
