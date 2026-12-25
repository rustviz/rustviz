fn keep(_: String) {}

fn intact() {
    let b = Box::new(String::new());
    let n = b.len();
}

fn moved() {
    let b = Box::new(String::new());
    let s = *b;
    keep(s);
}

fn by_match() {
    let b = Box::new(String::new());
    match *b {
        value => keep(value),
    };
}

fn selected(flag: bool) {
    let b = Box::new(String::new());
    if flag { keep(*b); }
    let n = 1;
}

fn both(flag: bool) {
    let b = Box::new(String::new());
    if flag {
        keep(*b);
    } else {
        let s = *b;
        keep(s);
    }
}

fn early(flag: bool) {
    let b = Box::new(String::new());
    if flag {
        keep(*b);
        return;
    }
    let n = b.len();
}

fn refilled() {
    let mut b = Box::new(String::new());
    let s = *b;
    *b = String::new();
    keep(s);
}

fn reset() {
    let mut b = Box::new(String::new());
    keep(*b);
    b = Box::new(String::new());
    let n = b.len();
}

fn conditional_fill(flag: bool) {
    let mut b = Box::new(String::new());
    keep(*b);
    if flag { *b = String::new(); }
    let n = 1;
}
