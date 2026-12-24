# Marks on a row with several conditions

**1,495 marks in 216 programs have at least two distinct phrases.** Of those, 1,347 have two and 148 have three. 92 further marks in 34 programs carry two or more decision identities with the same words.

The raw count is 1,587 marks on 221 of the 4,706 programs. A mark counts once when a single event on it takes more than one ambiguous decision on the row. Two mutually exclusive events on a dot do not suffice. Each dot, arrow and function sign counts separately. These are structural candidates. They include repeated tests and conditions that imply one another. I have not assumed that every such mark misleads.

The examples quote the actual hover. No combined phrasing has been introduced.

## skipped_moves_return_leaves_above_both_moves.rs

`x>v@L3:arrow:move`

> When b is true, x moves to v.

When a is true · When b is true

If a is false, control leaves before the move even with b true.

```rust
fn run(a: bool, b: bool, x: String, y: String) {
    let v = loop {
        if a { break if b { x } else { y }; }
        return;
    };
    drop(v);
}
```

## vfix14a2_nc5_break_if_value.rs

`n@L10:dot:acquire`

> When d is true, n gets a D. When d is false, n gets a D.

When c is true · When d is true

The break gives n a value only on a pass with c true. The inner choice is between a and b.

```rust
// vfix14a2 NC5 (ver14 P051, probes/w/S06/p051_run.rs): the break's value is a
// or b by the test inside it; this Drop-printing run shows n holds a when d
// is true and b (with a dropped) when d is false.
struct D(&'static str);
impl Drop for D { fn drop(&mut self) { println!("  drop {}", self.0); } }
fn g(c: bool, d: bool) -> &'static str {
    let n = 'outer: loop {
        let a = D("a");
        let b = D("b");
        if c { break 'outer if d { a } else { b }; }
    };
    println!("  n holds {}", n.0);
    n.0
}
fn main() { println!("d=true:"); g(true, true); println!("d=false:"); g(true, false); }
```

## progen_1906_review_payload_entry.rs

`s>drop@L2:arrow:move`

> In the (Some(s), _) arm, s moves into drop.

When c is true · In the (Some(s), _) arm

The call requires c and a successful pattern match.

```rust
fn run(mut o: (Option<String>, i32), c: bool, d: bool) {
    if c { let (Some(s), _) = o else { return }; drop(s); }
    if d { o = (None, 0); } else { o = (None, 1); }
}
```
