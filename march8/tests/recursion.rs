//! Slice 3 (docs/MACHINE.md): recursion. A family applied again to the same
//! types inside its own application is compiled as an instance, a word of
//! its own; its calls to itself are typed by a ghost, the results of the
//! alternatives that finish without recursing (doc/design/TYPES.md 2.7).
//! Instances that apply one another are a group, one word.
use march8::{Kind, Op, Session, machine};

fn session(pieces: &[&str]) -> Result<Session, Kind> {
    let mut s = Session::new();
    for p in pieces {
        s.eval(p).map_err(|e| e.kind)?;
    }
    Ok(s)
}

fn cells(pieces: &[&str]) -> Result<Vec<u64>, Kind> {
    Ok(session(pieces)?.machine.stack)
}

/// The code of `src`, after `pieces` have run.
fn code(pieces: &[&str], src: &str) -> Vec<Op> {
    let mut s = session(pieces).unwrap();
    s.compile(src).unwrap().0
}

const FACT: &str = "zero: 0 eq? ;
    fact: < i64 zero? >. drop 1 ;
    fact: < i64 >. dup 1 -+ fact * ;";

#[test]
fn families_recurse_through_their_instances() {
    assert_eq!(
        cells(&[FACT, "5 fact 0 fact 10 fact"]).unwrap(),
        [120, 1, 3_628_800]
    );
    // From a value known only at run time.
    assert_eq!(cells(&[FACT, "6", "fact"]).unwrap(), [720]);
    // Inside another word.
    assert_eq!(cells(&[FACT, "ff: 5 fact ; ff"]).unwrap(), [120]);
    // `fact` is called as its i64 instance, last, so as a tail call; at 0
    // its guard is decided now, and it folds.
    let c = code(&[FACT], "5 fact");
    assert!(
        matches!(c[..], [Op::Lit(5), Op::Tail(_), Op::Return]),
        "{c:?}"
    );
    assert_eq!(code(&[FACT], "0 fact"), code(&[], "1"));
    let fib = "zero: 0 eq? ; one: 1 eq? ;
        fib: < i64 zero? >. ;
        fib: < i64 one? >. ;
        fib: < i64 >. dup 1 -+ fib swap 2 -+ fib + ;";
    assert_eq!(cells(&[fib, "15 fib"]).unwrap(), [610]);
    // With value patterns, no helper words: 0 and 1 are their own results.
    let fib = "fib: < 0 >. ; fib: < 1 >. ;
        fib: < n >. dup 1 -+ fib swap 2 -+ fib + ;";
    assert_eq!(cells(&[fib, "15 fib", "20", "fib"]).unwrap(), [610, 6765]);
    let s = session(&[fib, "10.0 fib"]).unwrap();
    assert_eq!(s.show(), "<1> 55.0");
}

#[test]
fn instances_are_compiled_once_and_shared() {
    // Two words applying `fact` to an i64 call one instance.
    let words = "aa: fact ; bb: 1 + fact ;";
    let a = code(&[FACT, words, "7"], "aa");
    let b = code(&[FACT, words, "7"], "1 -+ bb");
    assert_eq!(a.last(), Some(&Op::Return));
    assert_eq!(a[a.len() - 2], b[b.len() - 2]);
    assert!(matches!(a[a.len() - 2], Op::Tail(_)));
}

#[test]
fn the_ghost_takes_the_type_of_what_it_meets() {
    // The base's literal 1 becomes the f64 the step multiplies.
    let s = session(&[FACT.replace("i64", "f64").as_str(), "5.0 fact"]).unwrap();
    assert_eq!(s.show(), "<1> 120.0");
}

#[test]
fn a_recursive_clause_may_come_before_the_base() {
    // The step is guarded and tested first, but the base, with no guard,
    // finishes first while compiling, and types the recursion.
    let down = "positive: 0 gt? ;
        down: < i64 >. ;
        down: < i64 positive? >. 1 -+ down ;";
    assert_eq!(cells(&[down, "5 down", "3", "down"]).unwrap(), [0, 0]);
}

#[test]
fn tail_calls_run_in_constant_space() {
    // A million levels would exhaust the machine's 16384 return frames.
    let sumto = "zero: 0 eq? ;
        sumto: < i64 i64 zero? >. drop ;
        sumto: < i64 i64 >. swap over + swap 1 -+ sumto ;";
    let mut s = session(&[sumto]).unwrap();
    s.fuel = 50_000_000;
    s.eval("0 1000000 sumto").unwrap();
    assert_eq!(s.machine.stack, [500_000_500_000]);
}

#[test]
fn recursion_needs_a_case_that_finishes() {
    // No clause finishes without applying itself, so its results have no
    // types, an error where it is defined.
    assert_eq!(cells(&["loop: < i64 >. loop ;"]), Err(Kind::Mismatch));
    // Unless its signature promises them: then it is a loop, which runs
    // until the step budget is spent, in constant space.
    let mut s = session(&["loop: < i64 >. 1 + loop < i64 >. ;"]).unwrap();
    s.fuel = 100_000;
    assert_eq!(
        s.eval("1 loop").unwrap_err().kind,
        Kind::Run(machine::Error::Fuel)
    );
}

/// Two words each applying itself and the other: the second's instance,
/// compiled inside the first's, applies the first, so the two are a group,
/// one word, the first's code and then the second's (docs/MACHINE.md,
/// "Mutual recursion").
const PAIR: &str = "aa: < i64 [ 0 eq ] ? >. drop 1 ;
    bb: < i64 [ 0 eq ] ? >. drop 1 ;
    aa: < i64 >. 1 -+ dup aa swap bb + < i64 >. ;
    bb: < i64 >. 1 -+ dup bb swap aa + < i64 >. ;";

#[test]
fn instances_that_apply_each_other_are_one_word() {
    assert_eq!(cells(&[PAIR, "10 aa 10 bb 0 aa"]).unwrap(), [1024, 1024, 1]);
    assert_eq!(cells(&[PAIR, "7", "bb"]).unwrap(), [128]);
    // `aa` calls `bb`'s word, in which `aa` is laid out after `bb`, called
    // from where its code begins.
    let mut s = session(&[PAIR]).unwrap();
    let c = s.compile("10 bb").unwrap().0;
    let Op::Tail(cid) = c[1] else { panic!("{c:?}") };
    let Some(march8::Blob::Code(b)) = s.machine.blob(&cid) else {
        panic!("no word")
    };
    let ops = march8::code::decode(b).unwrap();
    assert!(ops.contains(&Op::Recur), "{ops:?}");
    assert!(ops.iter().any(|o| matches!(o, Op::RecurAt(_))), "{ops:?}");
    // Without outputs, typed by the clauses that finish.
    let pair = PAIR.replace(" < i64 >. ;", " ;");
    assert_eq!(cells(&[&pair, "10 aa 10 bb"]).unwrap(), [1024, 1024]);
}

#[test]
fn a_group_waits_for_its_results_types() {
    // `bb`, inside `aa`'s instance, applies `aa` before any of `aa`'s
    // clauses has finished: that alternative of `aa` waits, as one applying
    // `aa` itself would, and is compiled once the base has typed it.
    let pair = "aa: < i64 >. drop 1 ;
        bb: < i64 >. drop 1 ;
        aa: < i64 [ 0 gt ] ? >. 1 -+ dup bb swap aa + ;
        bb: < i64 [ 0 gt ] ? >. 1 -+ dup aa swap bb + ;";
    assert_eq!(cells(&[pair, "10 aa 10 bb 0 aa"]).unwrap(), [1024, 1024, 1]);
}

#[test]
fn three_in_a_ring_are_one_word() {
    let ring = "xa: < i64 [ 0 eq ] ? >. drop 0 ;
        xb: < i64 [ 0 eq ] ? >. drop 0 ;
        xc: < i64 [ 0 eq ] ? >. drop 0 ;
        xa: < i64 >. 1 -+ dup xa swap xb + 1 + < i64 >. ;
        xb: < i64 >. 1 -+ dup xb swap xc + 1 + < i64 >. ;
        xc: < i64 >. 1 -+ dup xc swap xa + 1 + < i64 >. ;";
    assert_eq!(cells(&[ring, "8 xa 8 xb 8 xc"]).unwrap(), [255, 255, 255]);
}

#[test]
fn calls_within_a_group_are_tail_calls() {
    // Three million calls back and forth, far past the machine's 16384
    // return frames.
    let pp = "ping: < i64 i64 [ 0 eq ] ? >. drop ;
        pong: < i64 i64 [ 0 eq ] ? >. drop ;
        ping: < i64 i64 [ 3 mod 0 eq ] ? >. 1 -+ swap 1 + swap pong ;
        pong: < i64 i64 [ 3 mod 0 eq ] ? >. 1 -+ swap 2 + swap ping ;
        ping: < i64 i64 >. 1 -+ ping ;
        pong: < i64 i64 >. 1 -+ pong ;";
    let mut s = session(&[pp]).unwrap();
    s.fuel = 200_000_000;
    s.eval("0 3000000 ping").unwrap();
    assert_eq!(s.machine.stack, [1_500_000]);
}

#[test]
fn a_descent_over_records_is_a_group() {
    // How deep brackets nest: `walk` applies `item` and itself, `item`
    // applies `walk` and itself, on a record of counted values.
    let nest = r#"rd: { toks: < string ary > ; pos: < i64 > ; cur: < i64 > ; top: < i64 > ; } ;
        adv: < rd >. dup pos' at 1 + pos' swap put ;
        here: < rd >. dup toks' at swap pos' at at ;
        ended: < rd >. dup toks' at length swap pos' at lt? ;
        deeper: < rd >. dup cur' at 1 + cur' swap put
          dup dup cur' at swap top' at max top' swap put ;
        shallower: < rd >. dup cur' at 1 -+ cur' swap put ;
        walk: < rd [ ended ] ? >. ;
        walk: < rd [ here "]" eq ] ? >. ;
        item: < rd >. adv ;
        item: < rd [ here "," eq ] ? >. adv item ;
        item: < rd [ here "[" eq ] ? >. adv deeper walk shallower adv ;
        walk: < rd >. item walk ;
        depth: < string >. words 1 0 0 { toks: _ pos: _ cur: _ top: _ } < rd >.
          walk top' at ;"#;
    let tests = r#""a [ b , , [ c [ d ] ] , e ] [ f ]" depth
        "x y z" depth "[ [ [ [ [ ] ] ] ] ]" depth"#;
    assert_eq!(cells(&[nest, tests]).unwrap(), [3, 0, 5]);
}
