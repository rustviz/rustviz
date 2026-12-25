struct Pair { left: String, right: String }
fn use_ref(_: &String) {}
fn use_opt(_: Option<&String>) {}
fn direct(p: &Pair) {
    let s = &p.left;
    use_ref(&p.right);
    use_ref(s);
    use_ref(&p.left);
}
fn reassign<'a>(mut p: &'a Pair, other: &'a Pair) {
    let s = &p.left;
    p = other;
    use_ref(s);
    use_ref(&p.left);
}
fn either(p: &Pair, c: bool) {
    let r = if c { &p.left } else { &p.right };
    use_ref(r);
}
fn wrapped(p: &Pair, c: bool) {
    let a = Some(&p.left);
    let b = if c { Some(&p.right) } else { None };
    use_opt(a);
    use_opt(b);
}
fn multiple(p: &Pair) {
    let a = &p.left;
    let b = &p.left;
    use_ref(a);
    use_ref(b);
}
fn read_copy(p: &(u8, String)) {
    let r = &p.0;
    let copy = p.0;
    let _ = (*r, copy);
}
