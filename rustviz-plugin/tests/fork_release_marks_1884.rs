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
