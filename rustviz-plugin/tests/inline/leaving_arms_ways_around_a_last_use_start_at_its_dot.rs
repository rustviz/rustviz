fn read(_: &String) {}
fn run(m: &mut String, a: bool, b: bool) {
    let r = &*m;
    if a {
        m.push('x');
    } else if b {
        m.push('y');
    } else {
        read(r);
    }
}
