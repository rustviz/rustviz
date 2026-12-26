fn choose(mut a: String, mut b: String, c: bool) {
    let r = if c {Some(&mut a)} else {Some(&mut b)};
    drop(r);
    a.clear();
    b.clear();
}
fn both(mut a: String, mut b: String) {
    let r = (Some(&mut a), Some(&mut b));
    drop(r);
    a.clear();
    b.clear();
}
fn one(a: String, b: String, c: bool) {
    let r = if c {Some(&a)} else {Some(&b)};
    drop(r);
    drop((a,b));
}
