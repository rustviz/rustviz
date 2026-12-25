// The Option's storage is released on both exits. The clear makes
// reading the Option illegal, but does not end its lexical scope.
fn read(_: &String) {}
fn stop_after_read(mut s: String, keep: bool, stop: bool) {
    let value = keep.then_some(&s);
    if let Some(r) = value {
        if stop { read(r); return; } read(r);
    } else {
        s.clear();
    }
    s.clear();
}

struct Guard<'a>(&'a mut String);
impl Drop for Guard<'_> {
    fn drop(&mut self) { self.0.clear(); }
}

// The closing brace belongs to the arm with the binding on
// either side of the decision.
fn earlier(flag: bool, mut value: String) -> String {
    if flag {
        let _guard = Guard(&mut value);
    } else {
        value.push('A');
    }
    value
}
fn later(flag: bool, mut value: String) -> String {
    if flag {
        value.push('A');
    } else {
        let _guard = Guard(&mut value);
    }
    value
}

fn main() {}
