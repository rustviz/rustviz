# The reasons marks need (texts' worker, 24 Dec, on 1a720775)

**One mark, one list of reasons; a sentence says one reason.** A reason has: what happens or holds, the places and loans in it, the instructions, and the ways on which it is so. If all of that comes with the mark, a maker needs no MIR, no types and no search. Arrows have theirs since 1a720775 (`Mark.why`, `Reason` in `facts/marks.rs`); the texts don't use it yet. Dots and lines have only parts of it.

Counts: 1,092 programs drawn with 1a720775 (`cp90.artifacts/tools/reasons.py`; the 100, set d, Book, learner, unseen sets). Programs named below are in `cp90.artifacts/fresh3` to `fresh8` or `rustviz-plugin/tests`. MIR is rustc's own; "borrow set", "regions" are the borrow checker's.

## 1. Arrows: 7,540, none without exactly one reason
| Reason | Arrows | Carries now | Comes from | Still missing for the sentence |
|---|---|---|---|---|
| **Goes** moved / copied | 3,255 / 1,585 | place, instruction that takes it, the one it arrives with, what it becomes, whether only a part of that | MIR: `Operand::Move/Copy` in an assignment or a call's arguments, or a call's destination, followed through places without a name | ways; the callee's written name; what is built around a part ("the new Command"); whether the type changes (`as u64`) |
| **Arrives** (through a `for` or `?`, or anew on each pass) | 71 / 174 | the same | MIR: `next`'s result, `branch`'s `Continue` | which of the two it is; ways ("On each pass", "When ? succeeds") |
| **Lent** shared / mut | 679 / 312 | loan number, where it leaves and arrives, whether on each pass | borrow set (`BorrowIndex`: place, kind, reserve location); regions for who has it | the lender's place where the loan has no number; who else gets it; whether it goes on to the caller |
| **Back** shared / mut | 361 / 224 | loan, holder's last use, where it ends | borrow set, and where it stops being in force | why it ends (last use, new value, scope); ways |
| **Given** | 428 | nothing | the signature: `arg_count`, the local's type | whether the type is Copy or a reference |
| **Returned** (value without a column) | 332, early 119 | where `_0` is written, early or not | MIR: writes to `_0`; `?`: `from_residual` | what is put into it (`Err(format!(..))`) |

- **Several places, one arrow:** 5 Goes, 1 Lent, 8 Returned, 185 Back. 15 Back stand for more than one loan. So `each` is a list, and conditions belong to each entry.
- **The ƒ of a call has the reasons of its arrows** (`Identity::merge`). A sign at an arrow's end has that arrow's one; a sign on a dot can have several.
- **248 shared Lent have no loan number.** rustc keeps no loan for a `&` made through another `&`, since nothing can conflict with it. Place and kind then come from the MIR statement (`Rvalue::Ref`), who has it only from regions. One `mut` has none either: `box_list_push_back`, self>caller L10, not looked into.
- **Known mistake in the filling:** an element read by index (`result[j][i] = matrix[i][j]`, `matrix_transpose` L7) counts as `Arrives`, its place is all of `*matrix`, and it "becomes" all of `result` with `part: false`. The element is known only from the index calls.

**What the texts still do wrong because they don't use it:** 87 Goes arrows say only "You can't use x after this", not the move they show; others say a write, a drop or a neighbour's borrow (`option_07` L9, `parser_07` L20 to L24). In all of those the reason has the right value now.

## 2. Dots: 23,146
A dot has a list of reasons, in the order of the instructions. `Mark.events` names events only; everything else is looked up again.

| Reason | Sentences | Must carry | Comes from |
|---|---|---|---|
| gets a value | gets / gets from f / gets as part / changes | place, from what (call, place, constant), first value or a new one, through which reference | MIR assignment or call destination; initialised before or not: rustc's `MaybeInitializedPlaces` |
| the old value goes | The old one is dropped | whether something is dropped, on which ways | drops after `ElaborateDrops` |
| goes | moves / copied, "can't use after" | as an arrow's Goes; whole or part; whether it is filled again | MIR, move paths |
| lends | borrows, for whom, until when | loan, who asks (call, closure, `for`, a variable), who keeps it after the call | borrow set, regions |
| new value holds a loan | It borrows x | the loans tied to the value, on **every** way | regions of its type against loans in force |
| a loan ends | ends / may end / isn't borrowed any more | loan, last holder and what became of it, ways, whether another loan of the place goes on | loans in force before and after |
| scope ends | goes out of scope, is dropped, if it still has its value, moved on L5 | whole, part, on some ways or nothing; where it moved | `StorageDead`, elaborated drops and their flags |
| a temporary is dropped | The temporary T is dropped here | type, ways | elaborated drops of unnamed locals |
| parameter arrives | The caller moves / passes | as Given | signature |
| only read | This line reads x | place | `Operand::Copy`, `Discriminant`, `PlaceMention` |
| nothing happens, the line changes | paths part; what the new line says | the lines above and below with **their** reasons | the drawing alone |

`falls` (the triangle) and the scope sentence must be **one** value; today they are two answers.

## 3. Lines and brackets: 27,583 and 1,491
| Reason (state) | Must carry | Comes from | Today |
|---|---|---|---|
| has its value | type, owns or not, may be changed and why not (not `mut`, behind `&r`) | local's `mutability`, type, `Deref`s in the place | the texts look it up |
| lent | loan, kind, **reserved or active**, who has it if it is the same on all of the line, until which row | loans in force on that edge; two-phase activation | `because` has loan, kind, holders |
| moved out / partly | each part with **its own** lines, certain or only on some ways | move paths, `MaybeUninitializedPlaces` | `gone` has place and instruction |
| refused | the holder, the loan it needs, the exact place that was moved, changed or dropped, and where | borrow set, conflicting access | `because.against` |
| not in scope yet | the variable, and where its `let` ends | `StorageLive`, HIR `let` span | the texts work it out |
| waits beside other code | no more | the drawing | `state.waits` |
| a reference or a value with a loan (bracket too) | what it points to, or the loans | regions, borrow set; exact target only if one place on every way | the texts follow pointers themselves (`points.rs`) |

**A variable's name (header):** copy or move, why it must be `mut` and by which instruction: type, `used_mut`.

## 4. Every reason needs its ways
All ways through the mark, some with a name, some without, or none that runs. This was the largest cause of false sentences. Rules that held:
- The condition belongs to each fact, not to the first sentence. The consequence has the condition of its move.
- "or" and "may" only if ways differ. Two parts moved on two rows are no "or" (`generic_04_pair` L10-11).
- Two ways meet: a name of a test further up counts only if nobody else comes to this row.
- rustc puts the shared clean-up of all `return`s on the row of one of them; an instruction's row doesn't say which way it belongs to.

## 5. Hard cases, each with a program
**The place, kind and holder of a loan** (repaired in 4e69977a: only a loan makes such a sentence)
| Program | What is hard |
|---|---|
| `closure_08_get_or_insert` L9 | the loan is `&mut`, the reference that is returned is `&`. Kind from the loan, never from the reference's type |
| `phone_01_add_or_update` L8-9; `learner/threads_arc_clone_loop` L9-11, `threads_return_from_closure` L8-14 | two-phase borrow: a `&mut` that is only reserved. One can read, not change; the loan is still mutable |
| `generic_08_box_of` L28 | a loan is broken by a move of `drawer.content`, not of `drawer`: name the place that is hit |
| `phone_04_many_numbers` L16 | the element comes from the Vec that `numbers` points to, not from the map |
| `text_02_word_count` L19 | `counts[word]`: the result keeps the loan of `counts`, not of `word`. Each argument for itself, by regions |
| `parser_05_calculator` L11 | `let (operator, rest) = line.split_at(1)`: two holders; no loan number here |
| two loans that read the same | don't merge loans by place and kind: one of them loses its holders (8 places the truth check contradicted, repaired before 4e69977a) |

**Ways**
| Program | What is hard |
|---|---|
| `option_01_take_name` L13, `stack_04_queue` L25 | one dot is the start of the way that matches and of the one that doesn't |
| `parser_01_basic` L26 | a loop's end is on a row the next pass runs through as well |
| `parser_04_split_words` L11 | a move in one arm, drawn on a line that goes on to the next arm |

**Drops: triangle and sentence** (open)
| Program | What is hard |
|---|---|
| `closure_04_map_cache` L9 L14, `closure_07_log` L8 | dropped, but the type is a closure or a generic without a name |
| `giveback_08_library` L32 | hollow triangle on a field, sentence about the whole |
| `option_01_take_name` L15, `option_04_linked_list` L17 L22 | an assignment drops a field's old value; no triangle. `*s = new` through a reference does too |

**Values on their way** (open in the texts)
| Program | What is hard |
|---|---|
| `option_07_current_task` L9 | the String becomes the inside of `self.current`: a part, behind a reference |
| `parser_07_describe` L20 L24 | the String goes into the new Command; `clone` gives no Command |
| `closure_05_count_matches` L7 | rustc packs a closure's arguments into a tuple nobody wrote |
| `matrix_transpose` L7 | elements by index, see section 1 |
| `parser_02_result` L11 L13 | one early return of a `?`, drawn on the statement's row and on the `?`'s |

**Names** (open): a function and a variable of one name: `phone_01` L8 (`entry`), `giveback_04_builder` L22 (`topping`), `shapes_06_drawing` L33 (`area`). One function has to write every name.

## 6. The six differences of round 4e69977a: test cases, not repaired
| Test, program | Asked for | Said now |
|---|---|---|
| learner, `match_guard_then_break_moves` L7 | password moves to opened | In this arm, opened gets a String |
| fixtures, `box_payload_whole_move_898` L19 | `*b2` moves to x | In this arm, x gets a tuple |
| fixtures, `match_tuple_literal_moves` L11, twice | t.0 moves to first, t.1.1 to second | In this arm, first gets a String |
| shapes, `cr_p01_strlit_arm` | s moves to t | t gets a String, with the arm's condition |
| pages, `threads_arc_clone_loop` L9-11 and `threads_return_from_closure` L8-14 | first text fits the line | first text says another state than the line, then it is repaired: the `&mut` for `push` is made before its closure argument, and only reserved until the call |

The first four rows have one cause: since 25e479f7 a move that holds only on a named way is told as what arrives (`make.rs::on_a_way`). Dropping `Claim::Moves` from that one line brings the move back ("In this arm, password moves to opened"); I tried it and took it back, as ordered.
