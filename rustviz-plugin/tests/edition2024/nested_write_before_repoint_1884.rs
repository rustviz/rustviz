fn see(text: &String) {
    std::hint::black_box(text);
}

fn nested(outer: bool, inner: bool) {
    let mut s = String::from("old");
    let t = String::from("new");
    let mut r = &s;
    if outer {
        if inner {
            s.push('!');
            r = &t;
            see(r);
        } else {
            see(r);
        }
    } else {
        see(r);
    }
}

fn converging(replace: bool, branch: bool) {
    let mut s = String::from("old");
    let t = String::from("new");
    let mut r = &s;
    if replace {
        s.push('!');
        if branch {
            see(&t);
        } else {
            std::hint::black_box(());
        }
        r = &t;
        see(r);
    } else {
        see(r);
    }
}

fn common_repoint(write: bool) {
    let mut s = String::from("old");
    let t = String::from("new");
    let mut r = &s;
    if write {
        s.push('!');
    } else {
        see(r);
    }
    r = &t;
    see(r);
}
