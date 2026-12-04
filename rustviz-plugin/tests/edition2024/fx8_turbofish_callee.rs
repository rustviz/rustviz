// fx8: a callee with a turbofish is named as written, without its generic
// arguments, parenthesized or not (it was the bare `new`).
fn main() {
    let a = (Vec::<u8>::new());
    let b = Vec::<u8>::new();
    let c = (String::from("x"));
    drop(a);
    drop(b);
    drop(c);
}
