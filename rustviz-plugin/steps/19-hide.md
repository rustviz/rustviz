# When can a helper leave the listing?

A call can refer to a helper supplied outside an excerpt. Its name and
interface still mean the ones in the file that rustc checked. A reader
must never see a different definition explain that call, a different
implementation of a trait, or a different reason why a value can be
copied. The excerpt need not compile on its own.

## A free function can change a visible answer

```rust
mod shelf { pub fn title() -> String { String::from("Maps") } }
use shelf::*;
fn title() -> i32 { 42 } // rustviz: hide

fn borrow() {
    let mut x = title();
    let y = x;
}
```

The page says that `x` is copied and that you can borrow it mutably
after the assignment. The compiler agrees. Remove just the little
function and the glob supplies `shelf::title`. The compiler now says
that `x` moved, E0382 for the proposed borrow. The implicit prelude
can do the same thing. A function called `Some` can take a String and
return an integer. The prelude constructor returns an Option of String.

Nor is looking for another free function inside the helper enough.
A macro there can install an inherent constant that wins over a
trait default. The constant can choose an array length and hence a
type on which a visible `Copy` impl depends. An opaque result can
expose an auto trait such as `Send` to callers according to the
hidden body. A `const fn` can itself compute the length.

## A sufficient class

Decide on the **complete compiled crate**, before choosing any
drawings or cutting the page. Require all of the following.

* An original ordinary free function at the crate root, in a file
  used once. Require a safe synchronous Rust header, no constant
  evaluation and no attached attributes. Exclude `main`. A test
  removed by configuration has no original body to select. A test
  compiled for a harness still has its attribute in the source.
  Check the original tokens too. Even an attribute discarded during
  expansion could otherwise be left on the next item.
* Take the compiler's tree of local definitions after expansion.
  The function may parent only lifetime parameters. A descendant
  introducing an item would require a first child, and a lifetime
  parameter is a leaf. This excludes an implementation even when
  its span points into a macro definition elsewhere. It excludes
  opaque results, closures and type and const parameters too.
* Protect names in the compiler's actual edition prelude. Refuse
  any crate with another glob import and any function named by
  an explicit import.
  An alias could itself be hiding another name. Use the resolver's
  identifier, including for raw and canonically equivalent spellings.
  If the prelude cannot be established, keep the code.
* Require an entire declaration on separate rows, including its
  visibility. Do not strand an outer attribute, documentation,
  another item or the end of a comment. Only the ordinary directive
  and whitespace may share the outside of these rows.

In a checked crate a second explicit value binding of the same name
at that root cannot coexist with the function. The weaker imports
that could lose to the function have been excluded. A closer binding
that wins still wins. A qualified reference to this root item can
only lose its target. No alias of the function needs to be followed.
Type and macro namespaces are unchanged. With the child condition,
erasure supplies no change to the set of implementations or to the
definitions of any surviving types. The ordinary body cannot be
called by constant evaluation. Each accepted helper therefore leaves
only a possible external reference. These conditions hold together
for any subset of the accepted helpers.

## Reading the printed file

The compiler premise alone misses two cases.

* Write `// This one takes ownership.` above `fn give(s: String)`.
  Removing just the function leaves the sentence above
  `fn look(s: &String)`. The page appears to say that the call
  consumes the String. The compiler accepts another read of it.
* Write `#[cfg(windows)] fn title() -> String` and hide the active
  `fn title() -> i32` on another system. Now the page shows the
  String signature and a copy of the result. With that visible
  definition active, rustc rejects a later borrow with E0382.

Read the **original tokens of the selected file** as well as
the compiled crate. For the second case take all identifier tokens
of the same name. Drop a raw prefix and compare in the compiler's
normal form, including decomposed accents. Admit the declaration
token itself. For every other occurrence require positive evidence
at those exact bytes of a value path resolving to this definition.
This includes passing the function as a value. An import, a
binding or a definition in *any* scope cannot be such a path.
Even an innocent occurrence removed by configuration has no
witness. A glob need not spell the name, so also keep the file's
written glob imports in the check. Keep the existing checks for
imports made by expansion and for the edition prelude.

A macro argument can have two jobs. In
`library!(String, title() { String::from("Maps") })` the macro can
use `title` to declare a function for another configuration *and*
call the local function in this configuration. The page would show
a String result being copied. The compiler sees the call returning
an integer. Even an exact reference and a call-shaped token in a
parenthesized list are insufficient.

Treat the input of an unknown macro or attribute as opaque. Only
relax this for a direct, resolved standard macro whose arguments
are expressions or formatting arguments. Check the definition of
the expansion at the original invocation. Spelling and forwarding
are insufficient. A local `println!` could be `library!` above.
Inside a known invocation keep the narrower syntax test too.
In `assert!(compare_strings(a, b))` and `println!("{}", title())`
the identifier starts a parenthesized argument and immediately
precedes its own argument list. Neither an import nor a declaration
can take that position in this grammar. A comma alone would also
match a variant in a braced list. Keep the helper when unsure,
even for inactive calls. Give the author the first unresolved
occurrence's line as well as the request's own line.

What else can a reader see? Partition the listing **before**
selecting any of the helpers.

* Walk upwards from the declaration through consecutive rows
  consisting of indentation and a single ordinary line comment.
  Include these rows, even for a heading which might describe
  more than one helper. Stop at a blank, another token or the
  edge of the file. A comment beside code stays with that code.
  If the run would start immediately after such a comment, keep
  the helper. For instance, the page could say “Rust refuses a
  second call of look” and lose “if give comes before it.” The
  compiler accepts both calls before `give`. An invisible directive
  cannot leave such a sentence on the page.
  A doc comment on the helper is an attribute and rules it out.
  Keep block comments intact. A visible separation remains even
  between a free-standing block comment and the next item.
  RustViz directives are already excluded from the printed
  text. Their original positions still govern author messages.
* The shebang, front matter, whitespace and delimiters keep their
  places outside the intervals. Real blank rows retain both
  number and height. A literal, even a multiline raw string,
  is one token. A line inside it cannot count as a comment,
  a name or a directive. The same goes for the contents of a
  block comment. No token other than whitespace straddles an
  omission boundary.
* The remaining tokens include attributes, unexpanded macro
  arguments and all the inactive code. Check names there too.
  The result is an excerpt of this configuration. It cannot
  explain every other configuration, interpret arbitrary prose
  or predict identifiers manufactured from other tokens by a
  different macro expansion. The visible gap says that the
  excerpt may lack an interface. For example, a call of an
  unseen `stop() -> !` can make later code unreachable.
* The original display rules for Unicode, tabs and escapes still
  apply. Compiler addresses precede XML quoting and browser
  offsets. The existing exclusion for substituted characters
  and the independent token and link checks still apply to the
  whole input. Colours, labels, notices and hover words describe
  the surviving drawings. No omitted row supplies a drawing,
  underlining target or site for an edit.

## Source numbers and page height

Keep the compiler's file. Mark the union of the intervals above,
then substitute **one unnumbered row per maximal run**. Adjacent
omissions share a row. A single intervening blank separates two
runs. Each approved interval supplies the identifier from its
definition once, as written. In order, these give “Line 8 not
shown: `give`.” or “Lines 8 to 10 not shown: `wait`, `ticket`.”
Use the colour of comments. Apply the listing’s direction rule
to each name. Without isolates two adjacent right-to-left names
can trade places on screen while the text still passes a string
comparison. Include the row even at either edge of the page,
even when it is the whole page.

The row has the space of one ordinary blank, subject to the
usual clearance from tall neighbours. It has no source number,
track or header. Each other row in the run contributes no height.
The page reader recovers the omitted rows from the compiler
item, the directive and the preceding tokens. It checks the
maximal runs, their wording and their positions as well as the
ordered complement and the absence of marks in each run.

A root helper occupies whole rows and introduces no other body
to draw. Preceding comment rows have no executable code. Every
surviving drawing, including its heading, links and edit positions,
has an interval disjoint from the omitted rows. Adjacency
**within** each surviving body is unchanged.

In particular, for a jump from 6 to 12 the next source position
is still line 12. Reconstructing source for an edit from an
excerpt requires restoring those line breaks. Deleting the bytes
and joining the printed rows would change `line!()`. The compiler
and the [edit probes](../../rustviz-lib/tests/common/page.rs) use
the original file, including the helper. A date, a UTF-16 range
and an [inline edit](19-strokes.md) still use the original line
and token, independently of how far down the page they appear.
A directive on an ordinary row loses only its line-comment suffix.
The reader must account for every retained prefix and token
link. Hidden definitions stay in the inventory
with their original headings. The call and its links belong to the
caller. A refused request has no effect on code or drawings and gets
one message for the author giving the reason at the request line.

## Premises

As in [membership](1-membership.md) and [arrival](source-and-arrival.md),
assume the pinned compiler's definition parents, expansion origins,
resolution, spans and tokens, fixed configuration and ordinary source
inputs. This is a statement about the ownership lesson. It does not
predict arbitrary procedural macro I/O, linker behavior, lints on
unused declarations, execution or the behavior of a replacement
implementation of an omitted helper. The compiler still checks the
whole original file, including every hidden body.
