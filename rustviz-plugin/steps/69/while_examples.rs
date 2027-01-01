fn make() -> String { String::new() }
fn take(x: String) {}

fn replace_then_take(c: bool, mut s: String) {
    while c {
        s = make();
        take(s);
    }
}

fn take_then_replace(c: bool, mut s: String) {
    while c {
        take(s);
        s = make();
    }
}

fn empty_body(c: bool, mut s: String) {
    while c {
    }
}

fn replace_once(c: bool, mut s: String) {
    while c {
        s = make();
    }
}

fn replace_twice(c: bool, mut s: String) {
    while c {
        s = make();
        s = make();
    }
}
