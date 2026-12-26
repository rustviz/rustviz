fn shared(mut s: String) {
    let r: &String = &mut s;
    drop(r);
    s.clear();
}
fn mutable(mut a: String) {
    let b = &mut a;
    b.clear();
}
fn ordinary(c: String) {
    let d = &c;
    drop(d);
}
fn argument(mut e: String) {
    read(&mut e);
    e.clear();
}
fn read(_s: &String) {}
fn nested(mut outer: String) {
    let inner: &mut String = &mut outer;
    let value: &String = inner;
    drop(value);
    inner.clear();
}
fn reference(x: &mut String) -> &String {
    &mut *x
}
fn long(mut g: String) {
    let h: &String;
    h = &mut g;
    drop(h);
}
fn field(mut pair: (String,i32)) {
    let p: &String = &mut pair.0;
    drop(p);
    pair.0.clear();
}
fn hidden(mut u:String) {
    let v: &String = &*(&mut u);
    drop(v);
    u.clear();
}
