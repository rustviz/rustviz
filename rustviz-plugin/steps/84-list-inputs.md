# 84. A list already in use and an input inside a macro

## One loan, one connected component

```rust
fn collect_a_label(mut label: String) {
    let mut labels = Vec::new();
    labels.push(label.trim());
    // Can label change here?
    println!("{}", labels.len());
}
```

The proposed page said the immutable borrow of label ended on L5.
The compiler agrees. Inserting `label.push_str("!");` at L4 gets
E0502 with the receiver of trim as the issue and labels at L5 as
the later use. The page check expected L3, refused the arrow, and
so lost the entire page. Putting the calls on one line lost it too.
The line numbers then agree but the links differ.

The error was saving a partial answer in the backwards sweep of
[20](20-borrowed-lists.md). That sweep orders demands by decreasing
start. It has seen the input of trim, the result on its way to push
and the later use of labels. At this stage there is a gap after
push. **The receipt of labels begins earlier than the borrow.**
Once added it bridges this gap. It reaches the issue by the lifetime
of the list element, even though the String arrived later. The date
saved on visiting the trim argument was never updated.

For each issue partition the union of the closed demand intervals
into connected components. The backwards sweep maintains the
components of the suffix already seen. Inserting a new interval
can only merge an initial segment in increasing order of start.
Taking the greater right endpoint, with the original tie breaking,
preserves both the union and the witness for its end. Equal starts
and a shared endpoint count as contact. Select the component
containing issuance **only after** this sweep. Discard its part
before issuance. A hole in the union stops it, even if the same
lifetime reaches an interval beyond the hole.

A keeper identifies which obligation exists at a cut. It has no
private answer to when this borrow ends. The independent page
reader can store just the end for the issue, with the earlier cut
on storage death or replacement and the actual last demand kept
distinct as before. The claim on the call uses the end of the
restriction. A borrowed line explains the last demand on the
object. Both look up the same reconstructed record. The separate
check that descendants fit inside the component still applies.
This covers inputs into any existing holder, including saved
operands and reservations, and multi-argument, aliased and nested
calls. It needs no recognition of push, trim or any vector type.

## Where a refusal can be witnessed

```rust
fn first_score(flag: bool) {
    let scores = vec![if flag { 1 } else { 2 }];
    println!("{}", scores.len());
}
```

Rustc accepts this program. In the earlier version the writer
found the written `if` inside the generated array and refused
that body. It now [draws the chosen input](84-chosen-inputs.md).
The page check used to look for the `if` down paths
consisting entirely of written expressions. It hit a generated
parent first, so even neighbouring functions disappeared.

Being generated disqualifies a token as a witness. It cannot
disqualify all descendants. Walk the HIR children through generated
layers, with no added source argument or call context there. At
the next written root resume the ordinary typed checks. In
particular a generated call cannot establish an argument position
or a call to drop. The construct, exact unexpanded span, spelling
and where needed type or resolved definition still have to agree.
No traversal into a different function body is allowed. This is
independent of the set of legal *drawn* operands. A reason for
refusing an operand can arise before its admission. A list of
shapes of accepted macro arguments would therefore be too narrow.

The mappings from exclusions to published words in the writer
and reader are separate checks on the notice. Both sides already
had the names of the constructs. Adding another reason or treating
a missing witness as a generic refusal would leave the missing
source evidence undetected.

## Checking an edit that closes a gap

In [change_the_list](84/storing_a_slice.rs) the unedited program
moves red after the list has received a new value. The page says
using first just above the move would keep red borrowed across
that move. Rustc rejects the edit with E0505, points to the
original borrow and move, then names books at the **later use
already in the program**. A test demanding that this last span
must be the inserted statement mistakenly rejected the page.

The hole lies at the reassignment. A read of first before that
assignment compiles. A read after the assignment, after the move
or even after the call reconnects the borrow. Rustc cites the
same use of books in all three rejections. Thus even an edit
after the move can have a different last-use witness.
In the public test require the exact linked issue and obstruction
in the same diagnostic, with a later use on the far side of the
obstruction. A refusal somewhere else in the file still fails.
None of this information from the edited compilation goes to
the producer or the page checker.
