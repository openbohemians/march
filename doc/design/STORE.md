# The store

*Drafted 2026-12-02; its questions decided 2026-12-03 (section 8); the
first step built 2026-12-03 (section 10), the second but for compiling
only what changed (section 11), the third with the whole store as one
text (section 12), the fourth (section 13), and the fifth (section 14);
each word its own id (section 15).*

Thomas, 2026-12-02: "One thing we have to do is move away from just seeing
one file -- unless our programs are going to be all one file? Was that the
plan?" It was not: the plan is a store, and one file is where march8 stands
until there is one (VIEWS.md 2: "The text stays the truth until there is a
store"). Then: "Draft the store design."

## 1. What is decided already

- **Low Stack is the code; the store keeps it** (VIEWS.md 2, 2026-11-30,
  Thomas: "That sounds spot on"). A word is kept by the hash of its Low
  Stack and a name is a label on that hash; merkle-champ is the store;
  text goes in, the store is the truth, views come out.
- **The dictionary and the global store are one** (2026-09-26): code and
  data are the same kind of entry, under namespaces. Thomas, 2026-10-24:
  "words [and] a namespace go hand-in-hand. a word like `+` is really
  `core.+` when fully expressed."
- **A module is a namespace,** its map with its imports and exports, and
  needs no construct of its own (SYMBOLIC-FORTH.md 16). Imports are
  ordered; every namespace imports the core; a name's clauses are one
  family wherever they are found, the namespace's own first, the core's
  last; and a name means what it means where it was written: march8
  expands each name a clause applies to its path there.
- **Code refers to what it applies by hash** (march4: a word's stored
  code named each word it applied by that word's CID, so its own CID
  covered everything beneath it; doc/lineage/march4.md, LINKING.md).
  march8's compiled code does so now: an instance refers to the instances
  it applies by CID. The store carries the chain up to definitions.
- **merkle-champ 0.2 has the parts:** maps and sequences with identities
  that do not depend on the order things were added, saving into objects
  kept by their SHA-256, and packs of objects (MCHPACK2) that are the same
  bytes for the same contents and are checked when read. march8 already
  depends on it, for arrays, strings and maps.

Waiting on the store: names that no cell uses yet, and `main` as a real
word (VIEWS.md 10); a definition's identity (march8/docs/MACHINE.md, "Not
yet"); imports pinned by their interface's hash (SYMBOLIC-FORTH.md 16).

## 2. What the earlier Marches teach

Each of March 1 to 5 built a store beside the system, and the system went
around it (doc/lineage/OVERVIEW.md). march1 hashed definitions into SQLite
and ran them by parsing their source again. march4 chained its compiled
code by hash but never stored the definitions, which had meaning only per
call site. march5 designed namespaces and interfaces with hashes, then
looked names up in one flat table, and read every node back from SQLite
as it ran.

So:

- **The chain of hashes runs through definitions,** not only through
  compiled code: march4's chain, kept where the program is written.
- **Every tool reads and writes the store:** `serve`, running and checking,
  with no second copy of the code to drift from it.
- **The store keeps the form that has outlived engines,** Low Stack, which
  march8 and `compiler/lower.march` produce alike, byte for byte. Compiled
  code is a cache kept by its CID, as march8 keeps it now, never the truth.
- **march5's best idea is kept:** names stay out of identities, and a
  namespace's interface is the hash of what it exports, so a change to a
  word it does not export changes nothing an importer pinned.

## 3. What is kept

A store is a tree of namespaces from the root, main, each a merkle-champ
map from names to entries:

- **a word:** its clauses, in the order defined, which is the order their
  conditions are tried in;
- **a namespace below,** by its last part;
- **`import#` and `export#`,** as a program writes them now;
- **the order of its words,** as the table shows them by word and as text
  is written out (question 5);
- **values,** later: the global store, state under the same paths as words
  (section 7).

A clause is kept as two things:

- **Its code: the Low Stack of the clause,** its signature and its body,
  without the word's name, which is the entry's key, and with each name it
  applies replaced by the hash of what that name finds where the clause is
  defined (section 4). The code is kept once by its hash, so two words with
  the same clause share it.
- **Its labels:** the names of its inputs, its comment, the name each
  reference was written as, and the text as written, less the names of
  the store's words (question 2, section 14).

The rule: what Low Stack keeps is code, and is hashed; what it drops is a
label, kept beside it. Low Stack already drops the names of inputs:

```
sign: < i64 [ n | n 0 gt ] ? >. drop 1 ;
```

lowers to

```
sign [ [ i64 . [ a var# . 0 int# ! gt . ] ? ] sig# ! . drop . 1 int# ! ] ;
```

where `n` has become the letter `a`. So `sign`'s first clause is stored as
that Low Stack with `i64`, `gt` and `drop` each replaced by the hash of
what it finds in the root, with the labels `n` for its input, the names
`i64`, `gt` and `drop`, and its comment. Renaming `n`, rewording the
comment, or renaming `gt`, changes no code. A name no cell uses yet is a
label like any other, which the text has no place for today (VIEWS.md 10).

Each clause's code has its hash; each word, namespace and the root has its
merkle-champ identity; the root's identity names the whole program. A
namespace's interface is the hash of the entries it exports.

## 4. Names, and the chain of hashes

- **Code refers by hash.** Each name a clause applies is replaced, where
  the clause is defined, by the hash of what the name finds there: its
  family as that namespace sees it, the clauses of the namespace's own,
  then of each import in order, the core's last, in the order march8 tries
  them. Choosing among them by type still happens where applied, while
  compiling; the hash fixes which clauses there are to choose from. This
  is SYMBOLIC-FORTH.md 16's "a name means what it means where it was
  written", one step on: where it was written, and as it was then.
- **Names are labels only.** Renaming a word, or moving it to another
  namespace, changes labels and no code, with no search and replace. A
  view shows each reference by the name that finds it where it is shown,
  or else by the name it was written as.
- **A change makes new hashes up the chain,** which is the point: a clause
  added to the core's `+` may change what a word that applies `+` means,
  and its identity says so. Within a store, the store carries a change up
  to every word that applies what changed, each checked again; one that no
  longer checks is listed for attention, not changed silently, as Unison
  does (Thomas, 2026-12-03: "in our own program I have to say it is hard
  to imagine not wanting them all to carry"). An import from another
  store stays as it was pinned until it is updated.
- **The old version stays** until it is purged (Thomas: "The old version
  doesn't go away (unless we purge it), so the old version is still
  there. Other programs using it would still work even after it is
  updated."). It is kept while a save reaches it; purging drops old saves
  and what only they reach.
- **Recursion makes a cycle,** a word that applies itself, or two that
  apply each other. A cycle is hashed as one group, with references inside
  it by position, as Unison does; MACHINE.md names the same cycle among
  compiled instances ("Mutual recursion").
- **A symbol applied from the stack** that is known while compiling is
  pinned as a name is; one known only when the program runs is looked up
  by name then, which the code asks for where it is written.
- **Primitives are referred to by a fixed name,** as march4 gave them fixed
  ids, so stored code keeps its hashes across march8s whose primitives are
  built differently.

## 5. Files, text and the page

- **In:** `march8 store add FILE` reads a file into the store, as march8
  reads a source now: a clause defined again with the same context
  replaces the stored one, and a new context is added after the word's
  last clause. A namespace's definitions are known before its clauses are
  expanded, as a source's are now, so a word may be applied before it is
  defined. `lower.march` first.
- **Out:** `march8 store export` writes each namespace as text, its words
  in their order and each clause's comment above it: what a file is now.
  The text is for reading, diffs and git, made from the store. A test
  reads it back and gets the same root identity.
- **The page:** `march8 serve STORE`. The table's edits write into the
  store, each making a new root. The left table lists the words of every
  namespace, not one file's. The code pane shows the namespace the cursor
  is in as text, typed into as now and read back into the store when
  saved, as Unison's scratch file is.
- **Running:** `march8 run STORE` applies `main`, a word in the root,
  which the `main` row becomes.
- **Compiling:** march8 compiles a namespace from the store, all its words
  known first. A clause whose code and imports have not changed need not
  be compiled again.

## 6. On disk, and history

- **A store is one file,** a merkle-champ pack of every object the current
  root reaches, and of the saves. A save writes a new file and renames it
  over the old, so a crash leaves the old one whole. `lower.march`'s store
  is small; stores that grow large can have packs appended instead
  (question 3).
- **Each save is kept:** the root it saved, the save before it, and when.
  So there is undo across sessions, and "what changed" between two saves,
  words added, removed or changed, is merkle-champ's diff of their roots.
- **The core is march8's, built in.** A store records the identity of the
  core it was made with, so a march8 with a different core shows it as a
  change. Later the core can be a namespace in the store, read only.

## 7. Not yet

- **Values under paths,** the global store: state kept in the same maps as
  words, after words work.
- **Imports pinned by interface hash,** and one store importing another's
  namespaces.
- **Merging** two lines of saves: merkle-champ's diff makes a three-way
  merge possible, namespace by namespace.
- **Views made from Low Stack alone,** its labels put back (question 2):
  for code that comes with no text, a word imported from another store.
- **Updates offered to other stores:** with a change, the list of its
  replacements, old hash to new, which a store pinned to the old can take
  when it chooses, as Unison's patches did.
- **A new version applying an old one** (Thomas: "A new version could even
  call an old one, if we wanted to allow it"): how code would name an old
  version, by its hash or by the save it comes from.
- **A family renamed apart:** a clause pinned to a family whose clauses
  have since been given different names has no one name that finds it;
  a view needs a way to show it.

## 8. Questions, now decided

1. **Carrying changes up:** decided (Thomas, 2026-12-03): within a store,
   a change carries to every word that applies it (section 4).
2. **The text as written:** decided (Thomas, 2026-12-03, of 2 to 4: "The
   rest seem fine"): kept as a label for the first step only, until views
   could make readable code from Low Stack and its labels, as the text
   kept would go stale at the first rename. Changed (Thomas, 2026-12-03,
   of keeping the text and taking the names out of it, or writing the
   text from the code: "2, go ahead"): the text stays, without the names
   of the store's words, which are put back from where each word is now
   (section 14). The text from the code waits for code that comes with
   no text.
3. **On disk:** decided: one file per store, written whole at each save,
   to begin; a directory of packs when stores grow large.
4. **Git:** decided: the text export is kept in git beside the store, for
   diffs and review.
5. **Order:** decided (Thomas, 2026-12-03): "Keep it. Though I find
   alphabetical order helpful, and I have learned to name things to suit
   that order: token_count is usually better than count_tokens." A
   namespace keeps the order of its words as one entry, so reordering
   changes the namespace's identity but no word's; a view may sort them
   alphabetically too.

## 9. First steps

1. **Built** (section 10). `march8 store add` and `store export`:
   `lower.march` into a store and back out, each clause's names replaced
   by the hashes of what they find, cycles hashed as groups. Tests: the
   export read back gives the same root identity, and each clause's code,
   its hashes put back as names, is march8's Low Stack for it.
2. **Built, but for compiling only what changed** (section 11). `march8
   run STORE`, and compiling a namespace from the store.
3. **Built, with the whole store as one text** (section 12). `march8 serve
   STORE`: the table writes into the store, and the left table lists every
   namespace's words.
4. **Built** (section 13). Saves kept, undo across sessions, and what
   changed between two saves.
5. **Built** (section 14). Renaming and moving words, labels only.

## 10. The first step, as built

Built 2026-12-03, `march8/src/store.rs`:

```
march8 store add FILE STORE     makes STORE, one file, from FILE
march8 store export STORE       writes it out as text
march8 store check FILE         each clause's code is march8's Low Stack
```

- **A clause's code** is its Low Stack on one line, from after the word's
  name to its `;`, each name it applies written as the words that name
  finds where the clause is defined, in the order they are tried: `#` and
  the identity of a word in the store or the core; `=` and a fixed name,
  for a primitive or a type march8 builds in; `^` and a place, for a word
  of the clause's own group. `sign: < i64 [ n | n 0 gt ] ? >. drop 1 ;`
  is kept as

  ```
  [ [ @{#4c6c0f…} . [ a @{=core.var#} . 0 int# ! @{#44a6db…} . ] ? ] sig# ! . @{=core.drop} . 1 int# ! ] ;
  ```

  where `#4c6c0f…` is the core's `i64` and `#44a6db…` the core's `gt`, each
  a word with clauses in `core.march`, and `drop` a primitive. A name
  that finds a word of the program and the core's word of the same name
  holds both, `@{#… #…}`: the family as section 4 has it.
- **A word's identity** is the hash of its clauses' codes, in the order
  they are tried. **A group,** words that apply each other or a word that
  applies itself, is hashed as one: its members ordered by their code
  with the group's own references left out, so names do not decide the
  order; each member's identity is the group's and its place in it.
- **Labels:** each clause's text as written, with a comment after its `;`;
  the `--` lines just above it; and each name it applies, as written. The
  names of inputs are not yet labels of their own: the reader has made
  them letters before the store sees them, so they are kept only in the
  text (step 5 took the names of words out of it, section 14).
- **The root** holds the program's namespaces as maps, its words by their
  paths; `order#`, its words where each first appears, comments standing on
  their own, blank lines, and `main`; and `core#`, the identity of the core
  it was made with. The code outside the clauses is the word `main` (VIEWS.md
  10); a program that defines a word `main` is refused for now. The core's
  words are hashed but not kept.
- **The tests** (`cargo test store`): `lower.march`'s export is the file,
  byte for byte, and read back gives the same root identity; saved and
  loaded, it is the same; each of its 269 clauses, its hashes put back as
  the names of the words they are found to be in the store, is march8's
  expanded Low Stack for it; renaming a word changes no code; a change to a
  word changes the code of a word that applies it; two words that apply
  each other keep their identities when renamed and defined in the other
  order; and namespaces, comments and `main` keep their places.

What `lower.march` showed (34 KB of text, a 292 KB store):

- 1,604 references by hash, 11 of them finding two words; 954 by fixed
  name, `drop`, `swap`, `var#` and the like; 16 groups, each a word that
  applies itself. No two words of it apply each other.
- Its 8 types and records, `tok`, `lab`, `parse` and others, have no
  clauses: each definition is kept as a clause, which is how 261 clauses
  in the table are 269 in the store.
- **Names a rule makes,** `or^5` and `or^7` (the core's `power#`), find no
  word, so they are kept by name, `@{?or^5}`, and looked up when applied.
  Pinning them means the reference holding the rule's identity. Open.
- **A type named in a signature is pinned through its conversions:**
  `i64` is the core's word `i64`, whose clauses convert to it (`i64: <
  int# >. …`, `i64: < string >. …`), so a conversion added to it changes
  every word whose signature names `i64`. That is the chain doing its job
  (TYPES.md 3.18 makes conversions the type's own), but it carries further
  than a type's meaning changes.
- **Two words alike but for which of them they apply,** `a: b ;` and
  `b: a ;`, cannot be told apart by code, so their names decide which gets
  which identity. Unison has the same case; it changes nothing they mean.
- **The text comes out word by word:** a word's clauses are written
  together, where its first was, so a file that interleaves two words'
  clauses comes back out with them gathered. `lower.march` does not.

## 11. Running from the store

Built 2026-12-03: `march8 FILE.store` runs a store as `march8 FILE` runs a
file, `--fuel` and the rest as before; `march8 store lower STORE` writes
the program it compiles.

- **The program is read from the code alone.** Each word's clauses, in the
  store's order, each reference put back as the path of the word its first
  identity names in the store, or among the core's words, are compiled as
  Low Stack; then `main` runs. The text kept as a label is not read.
- **Compiling by the names put back is compiling by the hashes,** because
  of a check: once the words are defined, each name put back must find, in
  the order tried, exactly the words its reference pinned. Refused:
  - a store made with another core than this march8's;
  - a reference to a version of a word the store no longer has, "old
    versions are not kept yet";
  - a name that finds other words than it was pinned to, as when an
    import is taken away and the change has not carried.
- **The cost:** march8's stage finds a word's family by its path, its own
  clauses then those found after it, so the store gives it paths. A word
  can be compiled only as the store has it now, not as an old version.
  Old versions, and words from other stores (section 7), want the stage
  to name a word by its identity.
- `lower.march` run from its store on `core.march` prints exactly what
  the file prints, 27,669 bytes; its `main` compiles to the same code,
  the instances it applies by the same content identities.

Not yet:

- **Compiling only what changed:** compiled code kept by the identities
  of the words it was compiled from, between runs.
- **Errors from compiling a store** point into the Low Stack it was read
  as, not into text.
- **A namespace compiled alone,** without the rest of the store.

## 12. The page on a store

Built 2026-12-03: `march8 serve FILE.store` (a store not there yet is
made when first saved).

- **The page is given the store written out,** its text as `store export`
  writes it, and works on it as on a file: the views, the table's edits,
  adding and moving rows. The left table lists every word in the text,
  which is every namespace's in the store.
- **Saving reads the text back into the store,** making a new root, and
  writes the store over the old one. The status line shows the store's
  identity, the first eight figures, all of it on hover: `store b219f8ec`
  for `lower.march` as it is.
- **Only text that compiles is saved** into a store, as Unison adds only
  what typechecks; otherwise the page says why and keeps the text, still
  marked modified. A file is still saved as it is.
- **The page shows the store's text after saving,** since the store keeps
  words and their order, not every blank line: two blank lines come back
  as one, a word's clauses together. The change is made as the table's
  edits are, an edit in the page that can be undone.

Not yet:

- **The namespace the cursor is in as the text** (section 5): the page
  shows the whole store as one text.
- **Each edit in the table making a new root** of its own: the store
  changes when the page is saved.

While building this, saving a file was found broken since 87c52f9
(2026-12-02): a change to the page's fonts had taken the save route with
it, and Ctrl-S failed silently. Restored.

## 13. Saves, and what changed

Built 2026-12-03:

```
march8 store add FILE STORE           saves FILE into STORE, after its last save
march8 store saves STORE              the saves, the last first
march8 store changes STORE [FROM [TO]]  what changed, the last two if not given
march8 store restore STORE N          saves STORE as save N had it, again
march8 store export STORE [N]         the text, as save N had it if given
```

- **A save is an object like any other,** kept by its hash: the root it
  saved, the save before it, and when. The pack's root is the last save,
  so every save before it, and every word as each had it, stays in the
  file. Saving keeps all the store held before, so nothing an earlier save
  reaches is lost; text that makes the root the last save made saves
  nothing. A store packed before saves were kept loads as saved once, at
  a time unknown.
- **The page saves the same way,** and its status line says which save
  it is: `store 6c14ab46, save 3`.
- **Undo across sessions is `restore`:** save N's root saved again, after
  the last, so the saves undone are kept too, and `changes` says what the
  undo undid.
- **What changed is merkle-champ's diff of two roots,** namespace by
  namespace, each word read as what it means:
  - `added`, `removed`;
  - `renamed`: a word removed and one added with the same code, renamed
    or moved, its code unchanged since names are labels;
  - `code`: a word whose own clauses changed;
  - `carried`: a word whose code changed only by what it applies, its
    clauses the same with their names put back (section 4: a change
    carries to what applies it);
  - `labels`: its text, comment or names as written, and no code;
  - `order`, `notes` (comments between words), `layout` (only blank
    lines), and `core`.

  A comment changed with code is said beside it. The words a change
  carried to are listed together.

`lower.march` with `pad` renamed `padded` everywhere, `upto` given
another body of the same type, a comment reworded and a word added:

```
save 1 to save 2: 1 added, 1 renamed, 1 code, 54 carried
  renamed  pad, now padded
  added    twice
  carried  split-at, and its comment
  code     upto
  carried  53 words, by what they apply:
          applied barred-at before block-line closed-at closes-block cut-word
          …
```

`upto` is applied, directly or not, by 54 of the 143 words; renaming
`pad` changed no word's code. Three saves of it are 432 KB, one 292 KB.

Not yet:

- **Purging** old saves and what only they reach.
- **Undo across sessions in the page:** the saves listed there, and one
  restored from there.
- **A save's message**, a line saying why, as a commit's.

## 14. Renaming and moving words

Built 2026-12-03, at Thomas's choice of keeping the text and taking the
names out of it, over writing the text from the code (question 2):

```
march8 store rename STORE OLD NEW     renames OLD, or moves it, NEW a path
```

- **No clause keeps the name of a word of the store's.** A clause's text
  is kept from after its word's name, each name of a word of the store's
  taken out, and where it was. The store's namespaces are the table of
  names: a path finds a word's hash, and a hash its path (and, since
  section 15, a word's id its path). A view, and
  the text written out, puts each name back as the path the table has
  for the word now. So a rename changes the word's entry and the order,
  and no clause, and `store changes` says `1 renamed`.
- **Each name is put back as it was written:** a word of the clause's own
  namespace by its last part, wherever the clause is, so `pad` moved to
  `fmt.pad` still applies itself as `pad` and `dotted` applies it as
  `fmt.pad`; one written by an import, `sq` for `math.sq`, less the same
  namespace; one written by its path, by its path.
- **The core's words and march8's keep their names in the text,** as
  they are not renamed in a store; so does a name that found nothing.
- **A rename is refused if the text would read back as other code:**
  the store written out is compiled again, and every word must have the
  same code. Renaming a word to `length`, which the core has, would add
  its clauses to the core's; moving `math.sq` out of `math` leaves
  `math.quad` applying a word its namespace does not see.
- **The page renames on a store:** the word's cell in the table edits
  its name, and Enter renames it in the store, the text saved first, and
  shows the text the store gives back.
- **A store made before** keeps its text with its names in it, and
  shows it as it was; saving it again takes them out.

`lower.march` with `pad` renamed `padded`, by its cell in the page or by
`store rename`: one entry changed, the text shows `padded` in its two
clauses and in `dotted`, and the program compiles to the same code.

Not yet:

- **Names in imports and exports:** `[| math.sq |]` names a word as a
  symbol, which a rename does not follow; one that would break is
  refused.
- **A name kept for the inputs** of a clause, apart from its text.
- **Renaming a namespace** at once, all its words with it.

The five first steps are built. Left from them: compiling only what
changed, and errors pointing into the text (section 11).

## 15. Each word its own id

Found 2026-12-03 while trying the page on namespaces: two words written
alike have the same code, and so the same hash:

```
math.sq:   < i64 >. dup * ;
math.tri:  < i64 >. dup * ;
math.cube: < i64 >. dup sq * ;
```

`cube`'s code holds that hash, and the text was shown by asking which
word has it: two did, and the one found last was shown. `store rename
STORE math.sq math.square` showed `cube` as `dup tri *`. It compiled to
the same code, but the text shown is what is saved, and once saved,
`cube` would apply `tri`, and change with it.

Thomas: "I do not see another way, so yes", to a word having an id of
its own. Built 2026-12-03:

- **Each word has an id,** random, 128 bits, as a uuid is: given when
  the word is first added, and kept while it is renamed, moved or
  changed. Not a count, which two stores would both have; not made from
  its name or its code, which is what failed.
- **Each reference keeps the id of the word it was written as,** beside
  the hash, as a label: the code and its hashes are as they were. A
  view puts back the path of the word with that id, while its code is
  the hash; else, as before, a word whose code it is.
- **Read from text, a word keeps the id of the word at its path** in the
  store it is read into, `store add` and the page's saving; so reading
  the same text again changes nothing, and adds no save.
- **A name changed in the text keeps the id too,** when the code is the
  same: a word at a path new to the store takes the id of a word gone
  from it with the same code, the nearest in the order if several are
  (Thomas, asked whether a changed name should be a new word or a
  rename: "I lean 2 as well", the rename). A wrong match changes nothing
  that runs, as the code is the same. A name and its code changed in one
  save is a new word, and `store changes` says one was removed and one
  added: rename first, then change it. Renaming in the store keeps the
  id whatever.
- **The same code still shares its hash** and its objects: the ids tell
  the words apart, not their code.
- **A store from before** has no ids; it shows its text as before, by
  the hash, and its words are given ids when it is next saved from
  text. A word without ids is kept as it was, so its identity is the
  same.

**What runs is the hash; the id only says which word it is a version
of.** Thomas: "how is an import reference tied to import code? If by id
then we are back in our old boat. We need it by CAS?" By CAS: `cube`'s
code holds `sq`'s hash, and runs that code, an old version once `sq`
changes, until the change is carried. The id is a label beside the
hash: it finds the name that word has now, while its code is still the
hash, and it says where the new version of the same word is when the
code is updated. Thomas: "there seems to be a toggle -- use these just
as they are pinned to a CAS and then a time when you want to say,
update all the named things to there most recent hash." So it is:
within a store, each save from text is that update, every change
carried (section 4); an import from another store stays as pinned until
it is updated, asked for.

Not yet: names in imports and exports kept by id, so a rename follows
them (section 14).
