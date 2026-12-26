// The departure and arrival of a transfer are different operations.
fn swap(mut x: String, mut y: String) {
    (x, y) = (y, x);
    drop((x, y));
}

fn partial(mut o: Option<String>) {
    let Some(s) = &mut o else {
        let n = 1;
        o = None;
        return;
    };
    let l = s.len();
    drop(o);
}

// The name in the declaration and final use has two code points.
fn composed(á: String) {
    let r = &á;
    drop(r);
    drop(á);
}

fn stop(_: &String) -> ! { panic!() }
fn stays(_: &String) { panic!() }
fn no_return(s: String, t: String, b: bool) {
    if b { stop(&s); }
    drop(t);
}
fn may_return(s: String, t: String, b: bool) {
    if b { stays(&s); }
    drop(t);
}

fn message(b: bool, mut s: String) {
    let r = &mut s;
    assert!(b, "{s}");
    r.clear();
}
