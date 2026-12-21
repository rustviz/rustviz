// lfT: a reference to what a Box points to, `&b` coerced to `&T` or an
// explicit `&*b`, is a builtin reborrow `&**_t` with `_t = &b` (no
// `Deref::deref` call). A Box's contents belong to the Box's owner, so
// the reborrow holds `_t`'s loan of b, as a `String` deref coercion's
// result does (D75.1): the field, binding or tuple part it is stored in
// is the holder, and its borrow's end is stated as that holder's, with
// no "If p.1 holds" hedge.
struct Two<'p> { a: &'p str, b: &'p i32 }

fn tuple() {
    let s = String::from("hi");
    let b = Box::new(5);
    let p: (&str, &i32) = (&s, &b);
    println!("{} {}", p.0, p.1);
}

fn explicit_field() {
    let s = String::from("hi");
    let b = Box::new(7);
    let t = Two { a: &s, b: &*b };
    println!("{} {}", t.a, t.b);
}

fn coerced_field() {
    let s = String::from("hi");
    let c = Box::new(8);
    let u = Two { a: &s, b: &c };
    println!("{} {}", u.a, u.b);
}

fn local() {
    let d = Box::new(String::from("x"));
    let r: &String = &d;
    println!("{}", r);
}

fn mutable() {
    let mut e = Box::new(1);
    let q: (i32, &mut i32) = (0, &mut e);
    *q.1 += 1;
    println!("{}", e);
}

fn main() {
    tuple();
    explicit_field();
    coerced_field();
    local();
    mutable();
}
