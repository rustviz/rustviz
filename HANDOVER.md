# The page's texts: handover

## Where this stands (24 December, session j7244)
**The texts and their old foundation are written new by another worker (Astra). Nothing here is to be repaired sentence by sentence any more.** What that worker needs from here is on one page: `cp90.artifacts/reasons.md`: the reasons marks need, where each fact comes from, the hard cases with their programs, the six differences of the last round.

| Commit | What |
|---|---|
| 25e479f7 | a sentence that holds only on some ways says so, each one; parts that moved have their own lines |
| 4e69977a | a sentence with "borrow" exists only with a loan: `lent.rs`, `Loan` can't be made elsewhere |
| 1a720775 | **every arrow carries the one reason it is drawn for** (`Mark.why`, `Reason` in `facts/marks.rs`, filled in `facts/graph_lines/arrows.rs`) |
| a30dcb7a | `tools/reasons.py` counts arrows by reason and shows what they say today |

**Not done:** `arrow_text` doesn't use the reasons yet; `between_ends`, `result_text`, `element_copied` and the substitute text in `meets.rs` are still there. Causes 3, 5, 6 and 7 of the 80 programs (names shared by function and variable, triangle and sentence, wording, missing sentences) and `truth-test.patch` rest. Dots and lines have no reasons yet.

**Checks:** a full round ran on 4e69977a: six differences, all in reasons.md, section 6; everything else passed. No round ran on 1a720775; there all 1,096 programs drawn give byte-identical pages, 0 texts changed, the plugin's 149 unit tests pass.

**Tools of this session** (`cp90.artifacts/tools/`): `quick.sh TAG BASE` builds, draws 1,096 programs, checks them and shows what changed, in one command; `fast.py` draws without cargo; `at.py DIR NAME:LINES` prints a drawn page's texts beside the code; `why.sh` shows why a text came out as it did.

The rest of this file describes the old texts, as they are on this branch.

State: the branch that has this file. The closed list of 28 sentences drives every text of a page, in 95 forms on 100 programs that readers had (`tools/forms.py` counts them; 217 before). Rulings and history: `PROGRESS.md` and `inbox/` of run j5923-g1. Which claim is which of the 28: `cp90.artifacts/claims-list.md`.

## How a text is made (`rustviz-plugin/src/account/`)
| File | Job |
|---|---|
| `page.rs` | takes the drawing's marks, finds the events each stands for, asks for its text; writes the data for the check |
| `make.rs` | **the makers.** `dot_text`, `arrow_text`, `quiet_text` (a dot without an event), `result_text` (an arrow without one). They return claims, never conditions; `compose` groups equal claims and puts the words in front |
| `ways.rs` | **`ways_of`: the only place that decides on which ways a sentence holds** (all, one that has a name, "may", never). `Case`, the words in front, can't be constructed elsewhere. `who_leaves` names an early exit |
| `claim.rs` | `Claim`, the sentences as data, and `long`, the only English |
| `say.rs` | borrows (`lends`, `borrow_for`, `borrow_over`) and the states of lines (`state`) |
| `loans.rs`, `keepers.rs` | who has a loan, through which calls, until when |
| `points.rs`, `place.rs`, `paths.rs`, `index.rs` | what a reference points to; names of places; names of tests; look-ups |
| `meets.rs`, `rest.rs`, `scope.rs`, `shared.rs` | dots where only the line changes; a line's text against its state; what is left out; two marks on one spot |
| `names.rs`, `notes.rs` | the text on a variable's name; the warning of a page with a silent mark |

## Decisions, with their reason
- **The page tells the checker's view, not what the program computes.** So no passes, values or "this closure changes n when it runs".
- **A form that hardly ever occurs is not said.** Readers' finds sat in forms that 1 to 5 of 100 programs have. An option of `Claim` that is that rare goes out of the type (unless the maintainer approved it word for word: sentences 4, 5, 22, 24); the maker says the next plainer sentence that is true, or nothing. Before adding a variant: how many of the 100 programs have it?
- **Words in front only before a value's arrival, the end of a scope, and a loop's last pass** (`make.rs::on_a_way`). The end of a borrow on some ways: "may end here". A call's own borrow, a read: no condition, the line's code does it.
- **Who has a borrow is told only if it is the same on every way and row beside the line**; else "is borrowed", without a name. On some ways not lent at all: only what one can't do.
- **A maker that can't say something says nothing** and notes it (`refuse`): lines `refused` in the output of `RV3_ACCOUNT_OUT`.
- **Borrow sentences come from the loan, never from how the line is written.** "Until it returns" only if rustc has no holder after the call; if nobody can be named, only that it is borrowed.
- **The triangle decides 21 and 22** (`Mark::falls`): filled "Its String is dropped here.", hollow "If it still has its value, that is dropped here." (of a value that is only partly left: "s goes out of scope."), none: nothing, or where it moved.
- **A field** says "is dropped with p" and nothing where nothing of it is dropped.
- **An arrow lies where the value arrives**; if that is another row than the event's, it tells what arrives ("On L13, x gets …", "x keeps the borrow of s from L4").

## What comes next
1. The readers' result on unseen programs. The bar: 0 or 1 of 20 with something false.
2. The rare forms that stay (`outbox/rare-forms.md` of the run): mostly the mutable twin of a common one, and `Barred`.
3. `say.rs` is still the largest file: `borrow_for` and `borrowed_line` each decide a lot in one function.
4. `paths.rs::heading` gives a way its name; `every_way` in it proves the name. A name is trusted only if that passes.
5. Before the switch: the old texts' tests, `lint.sh`, clippy.

## Traps
- **rustc puts the shared clean-up of all `return`s on the row of one of them.** So a row can have points that aren't its code (`is_code` in `paths.rs`).
- **A place behind a reference has no value of its own:** `current.name` doesn't get a value when `current` is repointed (`lies_behind`).
- **Through a shared reference rustc follows no loan** (`is_tracked` is false): nobody knows from the loan who has it. Follow the call's result (`bound_from`).
- **An event can belong to a mark on another row** (a shared way out, a long `let`): `matches` finds it by its identity, not by its row.
- In the tables a missing sentence often is a field that no longer speaks at a brace; read the entry's page before changing it.
- `steve build` in front of every script that calls cargo, else each small call queues for itself.

## Scripts (`cp90.artifacts/tools/`, from the worktree's root, after `cargo build -p rustviz-plugin`)
| Script | Example |
|---|---|
| `show.py`: draws programs and prints their texts | `ALL_TEXTS=1 python3 cp90.artifacts/tools/show.py y18:4-8 y56` |
| `render.py`: draws a set into a folder | `RV3_ACCOUNT=1 xargs python3 cp90.artifacts/tools/render.py OUT < cp90.artifacts/learner.txt` |
| `gaps.sh`: marks without a text, by kind | `sh cp90.artifacts/tools/gaps.sh OUT /tmp/gaps` |
| `kinds.py`: how often each claim occurs, with an example | `python3 cp90.artifacts/tools/kinds.py OUT` |
| `lost.py`: what the old texts told and the new don't, by kind | `python3 cp90.artifacts/tools/lost.py OLD OUT 4` |
| `forms.py`: the forms of sentence and which are rare | `python3 cp90.artifacts/tools/forms.py OUT 5` |
| `step.sh`: build, draw the 100, Book and learner, count forms, show what changed | `S=SCRATCH sh cp90.artifacts/tools/step.sh NEW OLD 60` |
| `check.sh`: the truth check with its causes | `sh cp90.artifacts/tools/check.sh TAG OUT_DIR` |
| `nothing.py`: marks that had a text and have none, with the reason | `python3 cp90.artifacts/tools/nothing.py OLD OUT` |
| `measure.sh`: truth check on 223 programs and the readers' lists | `sh cp90.artifacts/tools/measure.sh V9 OUT_DIR FINDS_DIR` |
| `newin.py`: contradictions new against an older run | `python3 cp90.artifacts/tools/newin.py V8.tsv V9.tsv 4` |
| `tables.py`: takes failing expectations out of the tables, or lists them | `python3 cp90.artifacts/tools/tables.py LOG 'Scope('` |

Full rounds: a line `ROUND PLEASE <hash>` in PROGRESS.md; the result comes into `inbox/round-<hash>/`.
