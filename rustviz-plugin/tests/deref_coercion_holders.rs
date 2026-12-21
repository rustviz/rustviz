// lfS: a deref coercion (`&s` where a `&str` is expected) calls std's
// `Deref::deref`, whose result is a reborrow of what its argument points
// to: the place the result goes to holds the borrow, as `&s` stored
// there directly would (MIR: `_3 = &_1; _2 = <String as Deref>::deref(
// copy _3)`). The field, binding or tuple part it goes to is the holder,
// so its borrow's end is stated as that holder's, with no "If t holds".
struct Two<'p> { a: &'p str, b: &'p [i32] }

fn fields() {
    let s = String::from("hi");
    let v = vec![1, 2];
    let t = Two { a: &s, b: &v };
    println!("{} {:?}", t.a, t.b);
}

fn local() {
    let s = String::from("hi");
    let r: &str = &s;
    println!("{}", r);
}

fn tuple() {
    let s = String::from("hi");
    let v = vec![5];
    let p: (&str, &[i32]) = (&s, &v);
    println!("{} {:?}", p.0, p.1);
}

fn mutable() {
    let mut s = String::from("hi");
    let r: &mut str = &mut s;
    r.make_ascii_uppercase();
    println!("{}", s);
}

fn main() {
    fields();
    local();
    tuple();
    mutable();
}
