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
