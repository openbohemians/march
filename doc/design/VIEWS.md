# Views

Status: decided 2026-11-30 (Thomas: "That sounds spot on."). The views
of sections 4 and 5, the page of section 6, the form of section 7 and
the namespaces of section 8 built the same day.

## 1. Why

Thomas, 2026-11-30: "we are putting a lot of advanced ideas into this
language, very cool stuff, but the one thing we don't seem to be advancing
very much is how code it written. And how many weeks (and in my life,
decades of thinking about it off and on) have we now spent fussing with
what is primarily a question of *syntax*?"

Most of those weeks went to one cause. A line of text must say both what
the code is and how it looks, so it carries marks for facts the compiler
already knows:

| Mark | The fact it carries |
|---|---|
| `'` | a name as data, not applied |
| `.` | applied here |
| `< … >.` | a check, not code |
| `_`, letters, `[ a b \| … ]` | which place on the stack |

The last question before this one was such a mark: whether `i64 ! :`
(TYPES.md 3.18) is applied as `"7" i64 !` or `"7" i64' !`. In code kept
as data, applied or not is a fact about a node, and how it is shown is
the view's choice, which can change without changing the code.

The idea is not new to March. Text as one serialization of a
content-addressed store runs through March 1 to 6 (march5's SQLite store,
march6's images) and was dropped each time; march8 began from text.

## 2. The decision

- **Low Stack is the code.** It is already the canonical form: march8
  and `compiler/lower.march` lower to it alike, byte for byte. A word is
  kept by the hash of its Low Stack, and a name is a label on that hash,
  as Unison does, so renaming changes no code. merkle-champ is the store.
- **The surface is views of it,** more than one: a stack view, a names
  view, a view in mathematics' notation. A question of syntax becomes
  how a view shows a thing, and a wrong answer costs nothing.
- **Typing stays one way in.** Editing structure directly has a long
  record of feeling worse than typing (MPS, Lamdu, Hazel, blocks); Unison
  keeps structure and is typed into a scratch file. So text goes in, the
  store is the truth, views come out.
- **Forms** come last: a word edited as one form, its name, signature,
  clauses, examples and properties, as Smalltalk's browser shows one
  method at a time.

## 3. Concepts and context

Thomas's other idea, specifications as the program with machines writing
the code ("Programming through concepts and context", 2026-10-30), asks
who writes the code. If a model writes most of it, the surface matters
less for writing and more for reading and checking, which is views again.
March has much of that design already: a family's clauses are behaviors
under circumstances, a signature and a guard; properties are named
conditions (TYPES.md 3.17); and its "set effect", which clauses may apply
here and which is chosen, march8 can compute for a word. That design has
no executable foundation yet. The two may meet later; this decision does
not wait on it.

## 4. The stack view

The first view is one text cannot give: each clause with the types on the
stack after every step of its body. It goes at what the weeks of syntax
were most about, names against the stack (SYMBOLIC-FORTH.md 6.31,
COMBINATORS.md), since what makes stack code hard to follow is that the
stack is not seen.

Built 2026-11-30: `march8 view` reads source from stdin, `:view SRC` in
the REPL.

```
hyp: < f64 f64 >.  < f64 f64 >
  dup              < f64 f64 f64 >
  *                < f64 f64 >
  swap             < f64 f64 >
  dup              < f64 f64 f64 >
  *                < f64 f64 >
  +                < f64 >
  sqrt             < f64 >
;
```

- The stack is written as a check writes it, `< … >`, so a line reads
  back as March.
- It is what `;` finds as it checks a typed clause: the stage notes the
  stack after each token of the body, the body's own and not those of the
  words it applies. Nothing runs.
- A step is a word as written: `dup`, lowered `dup .`, is one, and so is a
  string or a bracket, `"ab"` lowered `[ … ] str# !`.
- A clause whose check fails shows the stack up to the step that fails,
  `+   -- fails here`, then the error.
- A clause with no signature, or with values for inputs, is checked where
  it is applied, not where it is defined, and the view says so.

- A recursive word is viewed once: the runs of its body that compiling
  its own application makes are not.
- A check that stops at a value known only as the program runs, the rest
  checked where the clause is applied, says so at that step.

Run over `compiler/lower.march` it shows the steps of 259 of the 261
clauses defined there, 12 of them stopping partway, and things the text
hides: `whole` gets `< i64 nil or >` from `i64 !`, a union written
nowhere in it. Its signatures are long, Thomas saw (2026-11-30: "some of
those signature are pretty long"), and the view says why: none is over 60
characters without its guards, and 68 are with them, 95 of the 123
guards naming every input to test one or two. A family of nine clauses,
`use-step`, writes `< naming tok string i64 string [ acc item stem len
tail | … ] ? >.` nine times. A named record was written field by field,
in the view and in messages, a `parse` some 200 characters; it is
written by the first name `;` gives it now.

## 5. The table view

A family is a decision table, so the second view shows it as one (Thomas:
"yes, build the table view", 2026-11-30): each word, its clauses rows of
when each applies and what it does. It is the "set effect" of section 3:
what a word does in each circumstance, side by side.

Built 2026-11-30: `march8 table` from stdin, `:table SRC` in the REPL.

```
use-step: < naming tok string i64 string >. … < naming >.
  [ acc item stem len tail | … ]
  when                                       then
  len 0 eq                                   drop drop drop add
  acc stem known                             acc cur' acc.cur stem item.spelling item.line taken put
  acc.cur.names length 0 gt stem "_" eq and  fails "the bracket names its inputs, so it has no `_`"
  len 3 eq                                   acc cur' acc.cur item.spelling item.line letter' stem 1 …
  …
  otherwise                                  drop drop drop add
```

- **Rows in the order chosen** (MACHINE.md, "Guards: the choice at run
  time"): by inputs, then those with guards as defined, then the one
  without, `otherwise`, wherever it was defined.
- **What the rows share is written once, above:** the inputs, as a check
  writes them; what the clauses leave, after `…`, a literal taking the
  others' type as a family's results do; and the names a guard or a
  body's bracket gives all the inputs, `[ acc item stem len tail | … ]`.
  What they do not share is a column, `inputs` or `leaves`.
- **A cell drops what is said above:** a guard its names, a body the
  bracket naming its inputs as above, and a last check of what it leaves.
- **A clause that fails, by `fail`,** shows its message, `fails "…"`.
- **A body over 56 characters is cut,** `…`; the stack view shows it
  whole.

It is read from where each clause is written, with what the stack view
found: nothing new is kept for it.

## 6. The page

The views so far are run after writing; the page shows them as it goes
on, typing in and views out (section 2). Thomas: "yes. that's a good
start" (2026-11-30).

Built 2026-11-30: `march8 serve FILE [--port N]` serves a page at
127.0.0.1, 8484 if no port is given: down the left, the words defined,
in the order defined, the one the cursor is in marked; in the middle,
the word the cursor is in, its name a heading, `#`, and each of its
clauses under its context as a heading below, `##`, as contexts are
written (march7's SURFACE.md, `## < i64 >`), the guard with it: under
each, the clause's stack drawn under each step and the word's table,
the clause's row marked; on the right, the file, with line numbers. The
views follow the text a quarter of a second after typing stops; Ctrl-S
saves the file.

- **The stack drawn,** not listed: each step written across the top, the
  types after it below, the deepest at the bottom, so a value left in
  place stays on its row, and each type its own color, the core's apart.
  A check that fails or stops marks its step.
- **Everything is a way back to the text:** a step, a table's row, a word
  or an error takes the cursor to where it is written.
- **While a bracket or a string is open,** nothing compiles, so the last
  views stay, dimmed, under the error.
- **It is small:** the server is Rust's own library, the page is in the
  binary, and each request compiles what is typed in a fresh session,
  about 10 ms, `compiler/lower.march` about 700 for both views. Each
  connection has its own thread, and one that says nothing is let go
  after ten seconds: a browser opens connections before it asks on them,
  and one waited on kept the rest unanswered (found in Chromium,
  2026-11-30).

## 7. The form

Thomas, 2026-11-30: "we are now going to start moving away from syntax
by separating the field into two, one for the input type signature and
one for the runtime condition." The middle panel of section 6 stays as
built; the form is a copy of it, `Views | Form` above the page, to see
how it works out.

Built 2026-11-30: in the form, each clause's `##` heading becomes
fields, and then its body too (Thomas: "And now the last field of the
words body (code)"):

| Field | `part`'s first clause | In the text |
|---|---|---|
| inputs | `string i64 i64` | the types its signature names |
| when | `text lo hi \| lo hi gt` | its guard, without `[ … ] ?` |
| body | `drop drop drop ""` | its body, lines and comments as written |
| leaves | `string`, found by its check | nothing: shown, not edited |

- **What a clause leaves is found, not written.** Thomas: "another for
  the output signature, but I guess that is automatically determined?"
  It is: the check knows the stack after the last step. One the check
  cannot follow to its end leaves what is known where it is applied, and
  says so.
- **Enter writes the fields into the text,** the signature as
  `< inputs [ when ] ? >.` and the body before its `;`, one edit there
  that can be undone there; what was not changed is left as written, its
  spacing and lines with it. In the body, Shift-Enter is a new line.
  Escape puts the fields back; one changed and not yet written is marked.
- **The text stays the truth** until there is a store (section 10): the
  form is a second way in, writing into the text, and the views follow
  it as they follow typing.
- A when of one word ending in `?`, `negative?`, is written as it is;
  more than one guard is shown and written as written.
- **The stack and the table are ruled** in the form, lines between the
  columns and the rows (Thomas: "a more table like display"); the views
  keep theirs as they were.

**Adding,** the form's way. Thomas asked for 'a "form way" to add a new
word, and also to add a new context-- signature and condition':

- **`+ context`,** under a word's clauses, opens a blank clause: inputs,
  when and body. Enter writes it on the line after the word's last
  clause.
- **`+ word`,** atop the words column while the form is shown, opens the
  same with a name above. Enter writes it after the word the page was
  on, a blank line on each side, or at the end of the file. A name
  already defined gets a context instead, after its last clause.
- **A name march8 refuses turns red,** and nothing else happens until it
  is fixed (Thomas: "the word should turn red and nothing else need to
  happen until it is fixed"): `quoted?`, a test, with march8's reason
  under it, "name it `quoted`". The page asks march8 as the name is
  typed, by compiling a clause of it alone, so the rules for names stay
  march8's.
- Either is written as a clause, `name: < inputs [ when ] ? >. body ;`,
  without a signature if neither inputs nor when is given; the page then
  moves to it. Escape leaves it unwritten.
- The form writes by what the last check found, so before it writes it
  waits for a check of the text as it is, and its writes take turns.

Every signature in `compiler/lower.march`, 260, comes back from its
fields as it is written, and every body, 261, a third of them over more
than one line, is found ending at the `;` the compiler ends it at.

## 8. Namespaces

Thomas, 2026-11-30: "How about namespaces? We need to think about how we
present that." The text stays as it is, a word defined by its path,
`math.sq:`, a namespace's imports and exports words of its own,
`math.import#:` and `math.export#:` (MACHINE.md); what changes is the
page.

Built 2026-11-30:

- **The words column is a tree.** The root's words first, as defined;
  then each namespace, which folds, its words and its own namespaces set
  in under it, each word by its last name, `sq`; and at the foot the
  core, folded, with its count, 133 words, its own and then its
  namespaces, `io`, `case`, which are the core's (SYMBOLIC-FORTH.md 16,
  2026-12-01). In the form, `+` beside a namespace adds a
  word to it.
- **A word's path is above its name,** each namespace on the way a link
  to its page: `main › math ›` over `cube`. The root is main, the
  program's own namespace (SYMBOLIC-FORTH.md 16), and its page names the
  file.
- **A namespace has a page:** what it imports, in order, the core last,
  as every namespace imports it; what it exports, or that it exports all
  its words; a table of its words, how many contexts each has and what
  it takes and leaves; and its namespaces, one level down, each a link.
- **In the form, imports and exports are fields,** names in order.
  Enter writes them into the text as the namespace's `import#` or
  `export#`, the one there replaced, a new one before the namespace's
  first word; emptied, the line goes. A word added to a namespace is
  written by its path after the namespace's last word, its name typed
  without the path, `math.` shown before the field.
- **The core can be read, not changed.** A core word opens on a page as a
  word of the file does, each clause as core.march defines it with its
  context, stack and table, none of them leading into the text. Most say
  they are checked where applied: the core's signatures name type
  variables, `over: < a b >.`. The server makes the core's views once, as
  it starts.

A namespace or a core word stays on the page until the cursor moves in
the code; a click there goes back to the word it is in.

**Words by context,** another view, and the one these headings point
to: the page groups contexts under a word, `##` under `#`, as march7's
SURFACE.md grouped words under a context. Thomas: "One of the things we
will ultimately do is show words by context. As you said, it is just
another view. But that view makes all the difference -- thinking in
terms of context."

## 9. Words by context

Decided 2026-12-01. A context is what a clause is chosen by: its inputs
and its condition, both written in its first bracket, `sign: < i64
positive? >.`. march8 already counts it so: a clause defined again with
the same inputs and conditions replaces the one before. Thomas: "I
figured context was input + condition. … I was about to say it could be
like a tree < ... > at the top and condition under it. But then it
occured to me it could be beneficial to see the grouping by condition
first. So there are two kind of views there as well."

Built 2026-12-01:

- **A namespace's page lists its words three ways:** by word, the table
  of section 8; by inputs; and by condition. The choice is kept.
- **By inputs, each inputs is a heading,** `< i64 >`, and under it the
  words with a clause for it, each a link to that clause; then each
  condition, set in under it, with its words. A word with three contexts
  is under three headings.
- **By condition, each condition is a heading,** `positive?`, and under
  it each inputs with its words, so the types sharing a condition are
  together.
- **A value an input must equal is a condition,** as march8 tests it:
  `fib: < 0 >.` is `< int# >` and `0`, `step: < i64 Down' >.` is
  `< i64 sym >` and `Down'`. A test is shown as written, `[ 2 mod zero ]
  ?`; a union of values, `< kind >`, is an input, by its name.
- **Several conditions nest in the order written,** as march7's contexts
  nested by AND: `odd: < i64 positive? [ 2 mod zero ] ? >.` is under
  `positive?`, under `[ 2 mod zero ] ?`.
- **Last come the clauses with no condition** (by condition) and those
  with no inputs or no signature, under `< >` (by inputs), as march7's
  `< >` came last.
- **Only the namespace's own words.** main's `< i64 >` doesn't list the
  core's `+`; the core's page lists the core's words the same three ways.

Thomas may change the inputs view once he has seen it.

```
## < i64 >                     ## positive?
   sq  cube  sign                 ### < i64 >   sign
   ### positive?                  ### < f64 >   sign
       sign                    ## 0
## < f64 >                        ### < int# >  fib
   sq                          ## no condition
   ### positive?                  ### < i64 >   sq  cube  sign
       sign                       ### < f64 >   sq
## < int# >
   ### 0
       fib
```

## 10. Next

1. Where a name in a body resolves: the word's own namespace, an import,
   or the core.
2. The steps inside a bracket applied where it is written, `[ … ] .`,
   which most of `lower.march`'s bodies are.
3. A clause with no signature viewed for inputs given, as it would be
   checked where applied.
4. The store: words by the hash of their Low Stack, names as labels.
5. More of a word in the form: the word edited as its table.

The head form of TYPES.md 3.18, built for `!` on 2026-10-27 and not
committed, waits on this: it becomes a question of how a view shows a
clause that matches a value.
