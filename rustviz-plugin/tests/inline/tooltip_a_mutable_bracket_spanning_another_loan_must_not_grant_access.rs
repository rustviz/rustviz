fn main() {
    let mut s = String::new();
    let m = &mut s;
    let r = &mut *m;
    r.push('a');
    m.push('b');
}
