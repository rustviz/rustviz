struct X { left: String, right: String }
fn nested() {
    let data = X { // rustviz: skip
        left: String::from("l"),
        right: String::from("r"),
    };
    let name = &data.left;
    let fun = || data.right.len() + name.len();
    let call = || fun();
    let _ = call();
}
fn pattern() {
    let p = Some((String::new(), 1u8));
    let Some((out, n)) = p else { return }; // rustviz: skip
    let known = (n, out);
    drop(known);
}
fn split() {
    let mut s = String::new();
    let r = &mut s; // rustviz: skip
    r.push('x');
    let view = &*r;
    let _ = view.len();
}
fn intermediate() {
    let mut s = 0;
    let mut a = &mut s; // rustviz: skip
    let b = &mut a;
    let t = &mut **b;
    *t = 2;
}
fn first_line() {
    let (one,
        two, // rustviz: skip
    ) = (String::new(), String::new());
    drop((one, two));
}
