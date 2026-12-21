// cn2 W2.0 (producer batch B): each mark below names a fact the MIR facts
// already hold. Arms a constant switch never takes, parts moved with their
// whole, a `?`'s value passed into a call, a field's value from its
// variable's call, reassignments that drop nothing, a reference's referent
// on an arm's lane.
struct D(u8);
impl Drop for D {
    fn drop(&mut self) { println!("drop {}", self.0); }
}
struct Outer { inner: (D, D), id: u8 }
impl Outer {
    fn take_inner(self) -> (D, D) { self.inner }
}
struct Holder<'a> { part: &'a String }

fn take(_s: String) {}
fn consume_copy(_n: u8) {}
fn pair() -> (D, u8) { (D(5), 1) }

fn never_taken_arm() {
    let s = String::from("s");
    let n = 1;
    match n {
        0 => take(s),
        _ => println!("other"),
    }
}

fn written_through_a_reference() {
    let t = String::from("t");
    let mut n = 3;
    let r = &mut n;
    *r = 0;
    match n {
        0 => take(t),
        _ => println!("other"),
    }
}

fn parts_with_their_whole(text: String) {
    let value = ((D(1),), D(2));
    drop(value);
    let o = Outer { inner: (D(3), D(4)), id: 1 };
    let kept = o.take_inner();
    drop(kept);
    let h = Holder { part: &text };
    drop(h);
}

fn try_into_calls(o: Option<u8>, r: Result<String, ()>) -> Option<()> {
    consume_copy(o?);
    take(r.ok()?);
    Some(())
}

fn field_from_call() {
    let got = pair();
    drop(got);
}

fn reassign_drops_nothing(c: bool) {
    let mut t = (D(6), D(7));
    t = (t.1, t.0);
    let mut x = Some(D(8));
    if let Some(a) = x && c {
        drop(a);
    } else {
        x = Some(D(9));
    }
    drop(t);
}

fn referent_on_arm(s: &mut String, o: Option<u8>, c: bool) {
    let m = &mut *s;
    if c {
        let Some(k) = o else {
            return;
        };
        m.push_str(&k.to_string());
    }
}

fn main() {
    never_taken_arm();
    written_through_a_reference();
    parts_with_their_whole(String::from("text"));
    let _ = try_into_calls(Some(1), Ok(String::new()));
    field_from_call();
    reassign_drops_nothing(false);
    referent_on_arm(&mut String::new(), Some(2), true);
}
