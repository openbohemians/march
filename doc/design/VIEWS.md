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
- **The text stays the truth** until there is a store (section 11): the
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
  file. (Later the root left the path, section 10.)
- **A namespace has a page** (replaced 2026-12-03 by its table, section
  12): what it imports, in order, the core last,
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
  word of the file does, its table, then each clause as core.march
  defines it with its context and stack, none of them leading into the
  text. Most say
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

Built first, 2026-12-01, as a tree on a namespace's page: each inputs a
heading with its words under it and each condition set in under that,
or each condition a heading with its inputs under it (commit c89cff7).
Thomas, having seen it, 2026-12-02: "You need some assistance with UI.
It's pretty rough. Let's start by keeping it simple -- a table view.
columns: word, context, takes, leaves. Then "by <what>" reorders the
columns accordingly. we will do the tree view, once the table view is
working." And: "the word list … becomes redundant when we have the word
list in the table."

Built 2026-12-02, in place of the tree:

- **The words column is a table,** a row for each clause: its word, its
  context, what it takes, what it leaves. The table takes the words
  column's place, wider; the word's page stays in the middle and the
  code on the right. Thomas: "Then the mid-pane can have various views:
  stack, table, maybe even an ast view we can add."
- **The context column is the condition only,** `positive?` (Thomas's
  choice); takes is the inputs, `i64`, so the two together are the
  whole context. A value an input must equal is a condition, as march8
  tests it: `fib: < 0 >.` takes `int#` with the condition `0`,
  `step: < i64 Down' >.` takes `i64 sym` with `Down'`. A test is shown
  as written, `[ 2 mod zero ] ?`; several are written one after
  another; a union of values, `< kind >`, is an input, by its name.
- **"by word", "by context", "by takes", "by leaves"** puts that column
  first and groups the rows by it: the groups in the order first
  defined, blank last, the rows of each as defined, its value written
  once, its cell open down to the next group. The choice is kept.
- **The table is ruled as the page's other tables,** lines between the
  columns and the rows, the header shaded (Thomas, 2026-12-02: "why did
  you change the table style so much? No vertical lines, no header
  bg").
- **Takes or leaves nothing reads "none";** blank is not known where
  the clause is defined, as for a clause with no signature, which is
  checked where it is applied.
- **"main | core" chooses whose words,** the program's or the core's;
  the middle stays as it is, and back on main it follows the cursor
  again. A row of the program
  puts the cursor on its clause, and the row the cursor is in is
  marked; a row of the core shows that core word. A word's path is its
  name, `math.sq`, and the namespaces are reached by the path above a
  word's name. A clause whose check fails is red.
- **A namespace's page no longer lists its words;** the table does
  (Thomas, 2026-12-02: "the main link still brings up the other table
  in the middle pane, which makes no sense any more"). It keeps its
  imports, exports and namespaces.
- **"Hide code" hides the code,** so the table has room (Thomas,
  2026-12-02: "We should make a toggle for hiding the source code, so the
  table then has room to stretch out"). The table and the word's page
  share the width, the table the more; a row still moves the cursor, and
  shown again, the code scrolls to it. The choice is kept.

```
by context:

context            word   takes     leaves
positive?          sign   i64       int#
                   sign   f64       int#
0                  fib    int#
1                  fib    int#
Down'              step   i64 sym   int#
[ 2 mod zero ] ?   even   i64       bool
                   sq     i64       i64
                   sq     f64       f64
                   sign   i64       int#
```

The tree comes back once the table works.

## 10. The table as the editor

Decided 2026-12-02. Thomas: "I have part of it figured. Text files are
too liberal, forms too coarse. So we use the table, add the instruction
body to the right side of the table, and make the table *editable*.
Then you have your whole program and we don't need syntactic dividers.
We can keep a map/tree view as well (in fact we will need the same thing
for inspecting map data later)."

- **A row is a clause, and its cells are edited.** The dividers, `:`,
  `< >.` and `;`, are the edges of the cells. Until there is a store
  the table writes the text, as the form does (section 7).
- **The columns:** word, names, takes, context, leaves, body, comment.
  The body is on the right. Leaves are as the check finds them, not
  typed, as in the form. A check that ends a body, what it leaves,
  `[ parts sep | … ] . < string >.`, is the leaves column's: the body
  cell does not show it, and it is kept as written when the body is
  (Thomas, 2026-12-03, of `join`'s body cell, which showed it and its
  names: "Why are the names still there? And the return type too?").
- **The names have a column of their own.** Thomas: "you make clear
  that naming them is just as important as typing them. so the names I
  think get their own column, and if they are used as local vars, well
  that is a boolean switch I guess -- not sure how we would handle that
  in the table exactly." Naming is optional (Thomas: "You don't *have*
  to name them (perhaps if they are obvious). Of course you do if using
  them as local vars."). A cell that uses the names begins with the bar,
  `| lo hi gt`, as a bracket that names its inputs writes them before a
  lone `|` (SYMBOLIC-FORTH.md 6.31); the names are its column's, and the
  text gets `[ text lo hi | lo hi gt ] ?`. The bar is per cell, a
  condition often using the names where the body is stack code, and
  marked, not guessed, as a name may be a word's name and hide it. A
  name no cell uses has no place in today's text, a signature naming
  nothing (6.31); it is kept once there is a store, and until then only
  where a cell uses it.
- **The comments have a column,** each `--` line above a clause in its
  row (Thomas: "a comments column, yes").
- **By word, the rows are in the order defined,** the order march8 tries
  a word's guarded clauses in (MACHINE.md). Other orders are for finding
  and reading. Thomas: "Yes it should show that order, but one can
  change the order for search and comprehension purposes, but you are
  right that the natural order is the go to for ensuring order. -- It
  would be nice if we didn't have order, but I am not sure we can get
  away from it in any reasonable way."
- **A long body shows its first line** and grows to its full height
  while it is edited.
- **The tree view stays,** of namespaces now and of a map's values later.
- **What the program runs is its own row, `main`,** the code of a file
  outside any clause, `io.stdin.read lowered toks' at letters render` at
  the foot of `lower.march`. Thomas: "Do like c and define main() ? but
  in our case something else?", and of a row named `main`, takes
  nothing, body what the file runs, the root being main already: "main
  is fine by me" (2026-12-02). Until there is a store it is the file's
  code outside its clauses, so how a file runs does not change.
- **The font is Adwaita Mono** (Thomas, 2026-12-02: "And we need a
  better font", then, of six set side by side in the table, in
  `lower.march` and in every character March's sources use beyond
  ASCII: "Adwaita Mono"). The page had been getting Noto Sans Mono,
  which has no `⋅`, `∑` or `∏` and draws `·` and `∙` alike, so the two
  clauses of `dot-op` looked the same. march8 serves its own copy, cut
  to the characters March uses, the one installed used first.
- **A character beyond ASCII shows its code point on hover,** in the
  table, the steps and a word's table: `· U+00B7`, `∙ U+2219`, as two
  may look alike in any font.

Built 2026-12-02, the first step (Thomas: "I want to get on to the
editable table"):

- **The seven columns,** the program's names, takes, context, body and
  comment edited in place; the word and what it leaves not yet, nor the
  core's. A press on a cell puts the cursor on its clause and the cell
  in editing, all of what it says, on as many lines as it takes. Enter
  or Tab writes it, Tab going on to the next cell and Shift-Tab back;
  leaving it writes it; Escape puts it back; Shift-Enter is a new line
  in a body or a comment. Each write is an edit in the code, so it is
  undone there, and the views follow it.
- **What a cell shows is what is edited:** takes as the signature
  writes them, the condition as the form's when, `"·" eq` for
  `[ "·" eq ] ?`, and the body as written, with its lines. A condition
  or a body that is one bracket naming the clause's inputs shows `|` and
  what follows the bar; the names are the condition's, or else the
  body's. Written back unchanged, every one of `lower.march`'s 261
  clauses is the text it was.
- **What cannot be written turns red,** saying why, and nothing is
  written: a `|` with no names, or names gone that a cell uses. Names
  nothing uses yet are kept by the page, shown apart, until a cell
  begins with `|`.
- **The comment is the `--` lines just above the clause,** written back
  in their place, and none if it is emptied.
- **The table finds each clause in the text as it is,** by its word and
  its place among the word's clauses, and so does the form, so that a
  write holds while the views are behind the text, as they are while
  it has an error.
- **With the code hidden, the table has two thirds of the width,** and
  its header stays in view.
- **`main` is a row where its code is,** or last if the file has none;
  it takes nothing. Its body is written in place of that code, or at
  the end of the file if there was none, and emptied, is gone, with its
  line; its comment is the `--` lines above it. Code outside the
  clauses in more than one place is edited in the code, saying so.

Then rows added and moved (Thomas: "Adding and moving rows first"):

- **Above the table, by `+ word`, are `+ context` and `↑ ↓`,** for the
  clause the cursor is in, the row marked. (They were first on each
  row, in a column of their own; Thomas: "that's not a very good setup,
  wastes space. I would put them up by `+ word`, e.g. `+ context` and
  the precedence arrows.") `↑` and `↓` move the clause earlier or later
  among its word's clauses, the order they are tried in, the comment
  above it going with it and the cursor too; the first goes no earlier
  and the last no later, and `main` neither. Moving a word among the
  other words is not done. The line with them stays in view above the
  table, which scrolls under it, its header in view.
- **`+ context` adds a clause of that word below its row,** and `+ word`,
  in Views as in Form, a new word after the word the cursor is in. The row
  being added is shown in place, not yet written, its cells edited as
  any other's; Enter writes it, as a clause with its comment above it,
  and Escape leaves it unwritten. A clause with nothing in it is not
  added.
- **A name march8 refuses turns red, saying why on hover,** and nothing
  is written until it is fixed, as in the form. A name already a word's
  adds a clause of that word, after its last.

Not yet: the word edited.

Then the middle. Thomas, of its table: "we will keep the table but
improve it. In fact we are repeating it three times just to highlight
the one used in a section. let's not do that. It belongs near the top,
shown once." It is shown once, under the word's name, the row of the
clause the cursor is in marked, and each clause below it has its
context and its stack; so for a word of the core, and in the form.
It is ruled as the page's other tables (Thomas: "Why do you get rid of
the table separator lines?"; only the form's copy had been). The
clause the cursor is in is marked in the table alone, not by a bar
beside its section, and a line is drawn above each section (Thomas:
"get rid of the side blue bar, what's up with that? And add a
dividing line between each section (above INPUTS).").

The path above a word's name no longer begins with the root (Thomas:
"at the very top is a link called `main >`, it seems completely
pointless"): a word in a namespace has `math ›` over `sq`, and a word at
the root, every word of `lower.march`, has none. The root's own page,
the file's imports and exports, is reached from nowhere now; when a
file has them, they will want a place. (They have one: a row of main's
table, section 12.)

## 11. Next

1. The middle: its table, kept and improved, shown once near the top
   (done); its stack; and maybe its syntax tree (Thomas, 2026-12-02).
   Next after rows: "And then I want to work on the STACK and TABLE
   side views."
2. The table as the editor, section 10: the word edited.
3. Where a name in a body resolves: the word's own namespace, an import,
   or the core.
4. The steps inside a bracket applied where it is written, `[ … ] .`,
   which most of `lower.march`'s bodies are.
5. A clause with no signature viewed for inputs given, as it would be
   checked where applied.
6. The store: words by the hash of their Low Stack, names as labels.
   Drafted in STORE.md (2026-12-02), its questions open.
7. The tree of contexts again, once the table works.

The head form of TYPES.md 3.18, built for `!` on 2026-10-27 and not
committed, waits on this: it becomes a question of how a view shows a
clause that matches a value.

## 12. The table as a namespace's map

Thomas, 2026-12-03, asked how the page should handle namespaces and
imports and exports. I had them on the namespace's page in the middle,
as lists that fit none of the table's columns. Thomas: imports and
exports are "just rows: a word name and the body where the value goes.
Our code table is essentially just a value of a row in the namespace
map above it." And "this is sort of where the state comes into play":
the global store's values (STORE.md 3) will be rows of the same maps.

So the words table shows one namespace's map, a row for each of its
entries, as the store keeps them (STORE.md 3):

```
main's table                       math's table
word      body                     word      body
import#   math.*                   import#   fmt.*
main      3 cube                   export#   sq cube
fmt       1 word                   sq        dup *
math      2 words, 1 namespace     cube      dup sq *
                                   geo       1 word
```

Built 2026-12-03:

- **First a namespace's imports and exports,** their names the body,
  edited there and written into the text as its `import#:` or
  `export#:`, emptied, the line gone. Not given, the cell says what
  holds without them: "none: the core only", "all its words". Main has
  no exports, as nothing is outside it.
- **Then a row for each clause of its words,** each word by its own
  name in it, `sq`, as before; a name typed in a namespace's table is
  that namespace's, and one with a dot is a path from main, as the text
  writes a definition's head: `square` renames `math.sq` to
  `math.square`, `fmt.pad` moves it to `fmt`. `+ word` adds a word to
  the namespace shown.
- **Last a row for each namespace in it,** in the order first defined,
  what it holds as its body, `2 words, 1 namespace`. Pressed, the table
  steps into its map, and the path to it is above the table,
  `main core › math › geo`, each namespace on the way a link back; `main`
  and `core` go to the top. The path above a word's name in the middle,
  `math ›`, steps the table there too. The core's namespaces, `io` and
  `case`, are stepped into the same way.
- **The table follows the cursor:** moved into a clause of a word in
  another namespace, into main's code, or into a namespace's imports or
  exports, the table shows that namespace, the row marked. Stepping
  elsewhere stays until the cursor moves into another word, or the code
  is clicked. A row of a namespace below the one shown is marked when
  the cursor is in one of its words.
- **The namespace's page in the middle is gone,** and the form's fields
  for imports and exports with it.

To consider (Thomas: "step in for now, but make a note to consider the
unfolding idea -- that has some nice properties to it if one can
accordion namespaces selectively"): a namespace's rows unfolded in place
inside the table above it, each namespace opened or closed on its own,
so that several can be seen and sorted together, where stepping in shows
one at a time.

Not yet: values of the global store as rows; names in imports and
exports kept by hash, so a rename follows them (STORE.md 14).

## 13. Colour

Thomas, 2026-12-03: "One thing that would help is syntax highlighting,
but that seems tricky. Is there a simple solution? If not, for now and
cell being edited doesn't need it I suppose, but the other calls could
with less trouble." For the code pane I proposed drawing a coloured copy
behind the text; Thomas: "The whole transparency thing seems
complicated. If we we want to keep the code pane editable then wouldn't
we use an off the shelf component library." Of the cells now and an
editor library later, or both at once, he chose the cells now ("I meant
1. I agree with you").

Built 2026-12-03, in the words table:

- **The code cells are in colour,** what it takes, its condition, what
  it leaves and its body: each literal in the colour its type has in the
  stack view, a number as `int#` or `dec#`, a string as `string`, a
  symbol as `sym`; a type's name in its own colour, every word of what
  it takes and leaves being one; comments and marks (`[ ] | . ! ?` and
  the rest) quiet; a name defined in bold. Light and dark alike.
- **The cell being edited is plain,** its colour back when it is left.
  A row that fails stays all red; imports, exports and a namespace's
  row are plain.
- **The words are found as the page finds them elsewhere,** strings and
  comments too, so a cell is split one way only.
- **The names a bracket gives its inputs are in italic** where they are
  seen, as a variable is in mathematics. Thomas: "the names, e.g. "parts
  sep", where they appear in the body (when `|` is used), they can be
  italic or bold or however best we might differentiate them." Bold is
  a name defined, so italic. A clause's names in its condition and body;
  a bracket's own inside it; a sequence or a map inside sees them, a
  quotation does not (march8/docs/MACHINE.md), so they are not marked
  in one. The names column is in italic too, to match (Thomas: "I
  wonder if the names columns should be italic too to match?").
  Adwaita Mono's own italic is embedded beside its regular and bold,
  cut the same way (116 KB). Names in a string's `\[ … ]` are not
  marked yet.

Next: an editor component for the code pane, CodeMirror, embedded in
march8 as the fonts are, with a mode for March from the same pieces.

## 14. Styles

Thomas, 2026-12-06, of the text as presentation: "syntax is becoming
less important. Our editable table already is evidence of that -- the
text form becomes *presentation*", and "we are also moving away from
human coding. So I would say the best judge for that *presentation*
format is really you." I asked for a word given as a record, a field
for each column, and taken back the same way. Thomas: "I think you
should, and I think the overall trick to this is via `fmt`. We can have
it support a few output styles. All equivalent, just organized
differetly (and our syntax rules for the origial form)." For the record
he pointed to his YAML 2.0 proposal (trans/yaml2), and to C0DATA: "we are
not limited to one b/c the syntax is becoming independent of the
underlying storage of it."

Built 2026-12-06, `march8 fmt --style code` and `--style record`, each
reading either:

- **`code` is March as the store writes it** (STORE.md), each word where
  its first clause is with all its clauses, a comment above a clause
  kept with it, and the code outside the clauses, `main`, where it
  first is. It is read, not compiled, so a source that does not compile
  yet is written too, and so is the core, which a store refuses for
  defining the core's own words; a clause defined again for the same
  context is kept, where the store keeps the last. Of the four examples
  and `compiler/lower.march`, it is `store export`'s text, byte for
  byte.
- **`record` is a YAML 2.0 stream:** `%YAML 2.0`, `---`, then one
  mapping, its words in order, each a mapping of the table's columns,
  `names`, `takes`, `context`, `leaves`, `body` and `comment`, those a
  clause has. What all a word's clauses say alike is said once, and
  each clause's own under `clauses:`:

  ```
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
  ```

  `names` are the labels (SYMBOLIC-FORTH.md 33); `takes` the rest of
  the signature; `context` a guard at its end, `[ … ] ?`, inside its
  brackets; `leaves` a last check on the body's last line. A body's
  first line is what follows the signature on its line, so a body
  written on the lines below starts with an empty one; the lines after
  are less the two spaces March indents them by. A value is plain where
  YAML 2.0 lets it be (6.1), a literal block, `|-`, where not, and in
  double quotes where a block cannot hold it, starting with a space.
- **The rest of a source:** a comment on its own is a YAML comment, and
  a blank line a blank line, which march8's reader keeps, as YAML 2.0
  lets a tool (11). `main` is the word `main`. A namespace's words are a
  mapping under its name, a namespace being a mapping with no `body`,
  `clauses` or `text` in it, and one coming back after others' words
  is written by paths, `a.h:`, a key being written once. An import or
  export list alone is the list, `import#: math.*`, for `import#: [|
  math.* |] ;`.
- **Nothing is lost:** a clause the fields cannot give back exactly as
  written, a comment after its `;` say, keeps its text whole, `text: |-`,
  from its `:`. Every clause of the core, the examples and
  `compiler/lower.march` is held by fields. Each reads back from its
  record as its `code`, and a record file runs as its source does,
  `march8 door.yaml`, a record known by its first line.
- **The record is a subset of YAML 2.0,** and march8 reads that subset
  alone: block mappings and sequences, plain, double-quoted and literal
  block scalars (`|`, `|-`), comments and blank lines. Flow
  collections, single quotes, folded scalars, anchors, references,
  tags, tables, a second document and a comment inside a word are
  refused, saying so. Oyl NG reads every record of the sources, and its
  data, assembled as above, is march8's code, comments aside.

Writing it, `store export` turned out to write a `main` spanning a
string of two lines twice, its lines not sorted before repeats were
taken out; fixed for the store and the styles alike.

One word (2026-12-06): `march8 fmt --word NAME` writes only that word,
by its path, its clauses and their comments, in either style, from code
or a record. `march8 put FILE` puts the words given it, code or a
record, each where the first clause of the word at its path is, that
word's clauses and the comments just above them taken out, and a word
new to the file after the rest; all else in FILE stays as it was, byte
for byte. Into a store, a `.store`, its text with them put is saved as
`store add` saves it, each word keeping its id by its path, and putting
what is there already adds no save. A comment on its own has no word to
go with, and `main` is in pieces between the clauses: neither is put.
No view shows a word's id yet, so a word is named by its path.

Not built: a table style, the page's table as text; C0DATA (Thomas's
co/c0-spec), as a style or as the store's own file; the page reading or
writing a record; and a word named by its id.
