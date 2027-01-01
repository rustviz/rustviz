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

## Source numbers and page height

Keep the compiler's file. Project it onto just the rows outside
the selected intervals. The displayed numbers jump. An author’s
blank line outside a helper still has its own number and height,
even when a directive leaves an empty prefix. A selected row has
no text element, gutter, track or height. Replacing its text by
spaces would fail to distinguish these cases.

A root helper occupies whole rows and introduces no other body
to draw. Every surviving drawing, including its heading, links
and edit positions, has an interval disjoint from the omitted
rows. Adjacency **within** each surviving body is unchanged.
Measure distances only between successive printed rows. An empty
set of survivors uses the empty page rule. The reader checks the
ordered complement of the omitted intervals and charges no marks
to an omitted row.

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
one message for the author.

## Premises

As in [membership](1-membership.md) and [arrival](source-and-arrival.md),
assume the pinned compiler's definition parents, expansion origins,
resolution, spans and tokens, fixed configuration and ordinary source
inputs. This is a statement about the ownership lesson. It does not
predict arbitrary procedural macro I/O, linker behavior, lints on
unused declarations, execution or the behavior of a replacement
implementation of an omitted helper. The compiler still checks the
whole original file, including every hidden body.
