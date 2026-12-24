// Both tests may fail. Only the second has a written arm in which
// another statement can stand before the diverging call.
fn check(a: bool, b: bool) {
    let mut s = String::new();
    let r = &mut s;
    assert!(a);
    if !b { panic!() }
    r.push('x');
    s.clear();
}

fn main() {}
