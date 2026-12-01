fn read(_: &String) {}
fn write(_: &mut String) {}

fn switch_edge(flag: bool) {
    let mut x = String::new();
    let r = &mut x;
    if flag {
        write(r);
    } else {
        x.push('x');
    }
}

fn same_row(flag: bool) {
    let mut x = String::new();
    let mut y = String::new();
    let mut r = &mut x;
    if flag {
        write(r); r = &mut y; write(r);
    } else {
        x.push('x');
        y.push('y');
    }
}

fn handoff(flag: bool) {
    let mut x = String::new();
    let r = &mut x;
    if flag {
        let next = r;
        drop(next);
    } else {
        x.push('x');
    }
}

fn alternatives(first: bool, second: bool) {
    let mut x = String::new();
    let mut y = String::new();
    let r = if first { &mut x } else { &mut y };
    if second {
        write(r);
    } else {
        x.push('x');
        y.push('y');
    }
}

fn reborrow(flag: bool, m: &mut String) {
    let child = &mut *m;
    if flag {
        write(child);
    } else {
        m.push('x');
    }
    write(m);
}

fn shared_copy(flag: bool) {
    let x = String::new();
    let r = &x;
    let copy = r;
    if flag {
        read(r);
    }
    read(copy);
}

fn shared_copies(flag: bool) {
    let mut x = String::new();
    let r = &x;
    let first = r;
    let second = r;
    if flag {
        read(r);
    } else {
        read(first);
    }
    read(first);
    read(second);
    x.push('!');
}

fn straight_repoint() {
    let mut x = String::new();
    let mut y = String::new();
    let mut r = &mut x;
    write(r);
    r = &mut y;
    write(r);
    x.push('!');
}

fn loop_body_repoint(mut required: bool) {
    while required {
        let mut x = String::new();
        let mut y = String::new();
        let mut r = &mut x;
        write(r);
        r = &mut y;
        write(r);
        x.push('!');
        required = false;
    }
}

fn caller_lender(flag: bool, m: &mut String) {
    if flag {
        write(m);
    } else {
        let _unused = String::new();
    }
}

struct Pair {
    left: String,
    right: String,
}

fn field_lender(flag: bool, m: &mut Pair) {
    let child = &mut m.left;
    m.right.push('r');
    if flag {
        write(child);
    } else {
        m.left.push('l');
    }
    m.left.push('!');
}

struct Holder<'a> {
    r: &'a String,
}

fn field_holder(flag: bool) {
    let mut s = String::from("s");
    let h = Holder { r: &s };
    if flag {
        read(h.r);
    } else {
        s.push('!');
    }
}
