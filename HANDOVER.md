# The page's texts: handover

State: the branch that has this file. The closed list of 28 sentences is built and drives every text of a page. Rulings and history: `PROGRESS.md` and `inbox/` of run j5923-g1. Which claim is which of the 28: `cp90.artifacts/claims-list.md`.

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
- **"May" where ways have met**, the arm's or exit's name where they part on this line. A condition after a join was wrong too often.
- **A maker that can't say something says nothing** and notes it (`refuse`): lines `refused` in the output of `RV3_ACCOUNT_OUT`.
- **Borrow sentences come from the loan, never from how the line is written.** "Until it returns" only if rustc has no holder after the call; if nobody can be named, "for something else".
- **The triangle decides 22 to 24** (`Mark::falls`); `left.rs` only says which part is left.
- **A field** says "is dropped with p" and nothing where nothing of it is dropped.
- **An arrow lies where the value arrives**; what happened on another row starts with "On L13,".

## What comes next
1. The attached truth check's table (inbox of j5923-g1): its causes first.
2. The readers' result on unseen programs. The bar is at most 3 of 80 with something false.
3. `say.rs` is still the largest file: `borrow_for` and `borrowed_line` each decide a lot in one function. `Until::Line` where the end has a name would say more.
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
| `nothing.py`: marks that had a text and have none, with the reason | `python3 cp90.artifacts/tools/nothing.py OLD OUT` |
| `measure.sh`: truth check on 223 programs and the readers' lists | `sh cp90.artifacts/tools/measure.sh V9 OUT_DIR FINDS_DIR` |
| `newin.py`: contradictions new against an older run | `python3 cp90.artifacts/tools/newin.py V8.tsv V9.tsv 4` |
| `tables.py`: takes failing expectations out of the tables, or lists them | `python3 cp90.artifacts/tools/tables.py LOG 'Scope('` |

Full rounds: a line `ROUND PLEASE <hash>` in PROGRESS.md; the result comes into `inbox/round-<hash>/`.
