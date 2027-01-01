# 84. The last use can be the tag read

```rust
fn check_the_list(mut book: String) {
    let mut pages = vec![&book];
    if let None = pages.pop() {
        book.push('!');
    }
}
```

The old page said RustViz could not check this function or the
version naming the result of pop first. Rustc accepts both. It
allows the change in either arm and afterwards. Moving that change
to just before pop gives E0502. With a named last page and another
use of it after the choice, the compiler still needs the loan in
the arms. With a mutable reference the conflicting access gives
E0499. This was checked for both match and if let, at 36 cuts
including a later print.

## What consumes the address

Compare the two operations in the pinned MIR. The discriminant
instruction reads the place containing the enum. The switch takes
the resulting integer. The latter does not read the enum. The
earlier account attached the named read to the switch. For an
unnamed result it charged the inputs to the call and never charged
the output to the read. Yet the returned Option may contain the
address received from the vector. The loan of the vector for pop
ends on return. The interior obligation can run on through the
read, even though no field is extracted on either arm.

For each variant test the ordinary case recognizer already checks
the last assignment before the switch. It must take the exact
place mentioned by the preceding statement. The switch must move
the private discriminant defined there, with no other use. Place
the one tag use at that assignment. A name supplies its current
receipt. An anonymous enum supplies the result of the adjacent
call. Record this last consumption separately from evaluating
the call, just as an initializer has its own inspection. In both
cases the switch still uses the same tested expression. No extra
test, branch or statement position is introduced.

## Duration and evidence

An anonymous result owes its interior lifetime positions from
the return boundary to that tag use. This is an ordinary consumer
of a product. Apply the same inclusion, connected component and
first conflict rules as for assembly and arguments. No editable
cut lies between the return and the read. Do not move the end
to either arm. A later requirement through another holder can
still outlast the test. A destructor, if owed, follows the
existing match or if let scope rule independently.

The written walk obtains this use from the operand of the choice.
Compiler replay needs the discriminant's local, the actual call
destination, its live interval and the exact transition for the
last requirement. The page check requires one inspection at the
end of every test of an anonymous enum, with its own call and
position. It reconstructs the loans from the typed positions
rather than consulting the proposed date. On a name, use the
usual read and its usual mark. For an anonymous result its sign
already says that its variant is tested. A release at that use
is the ordinary end dot, linked to the tested call and the source
of the loan. It makes no claim that pop kept the list borrowed
after its return, or that the compiler knows which variant arrived.
