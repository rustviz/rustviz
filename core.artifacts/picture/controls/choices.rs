fn alternatives(t: (bool, String, String)) {
    let ((true, x, y) | (false, y, x)) = t;
    drop((x, y));
}

fn one(t: (bool, String, String)) {
    let ((true, x, _) | (false, _, x)) = t;
    drop(x);
}

fn sequence(t: (bool, String, String)) {
    let (_, x, y) = t;
    drop((x, y));
}

fn discriminants(r: Result<Option<String>, Option<String>>) {
    match r {
        Ok(Some(_)) => (),
        Ok(None) => (),
        Err(Some(_)) => (),
        Err(None) => (),
    }
    drop(r);
}

fn guards(s: String, b: bool) {
    let mut a = String::new();
    if b { a = s; } else { a = String::new(); }
    drop(a);
}

fn main() {}
