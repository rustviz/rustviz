# Events on more than one path

The page can use the four fixed introductions for ? and for. No source test is available to the printer. The three examples below previously needed two separate conditions each.

These counts include all event occurrences, also at both ends of an arrow.

2,406 possible and 241,175 plain.

## skipped_moves_return_leaves_above_both_moves.rs

`x>v@L3:arrow:move`

> x moves into v.



When a is false, both inputs remain. Reaching the operand x selects the first transfer. After the break either x or y may be gone.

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

`n@L11:dot:acquire`

> a moves into n. b moves into n.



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

> s moves into drop.



The call requires c and a successful pattern match. Every way on which s exists passes it to drop.

```rust
fn run(mut o: (Option<String>, i32), c: bool, d: bool) {
    if c { let (Some(s), _) = o else { return }; drop(s); }
    if d { o = (None, 0); } else { o = (None, 1); }
}
```
