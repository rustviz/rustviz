fn see(text: &String) {
    std::hint::black_box(text);
}

fn nested(outer: bool, inner: bool) {
    let mut s = String::from("two references");
    let r = &s;
    let q = &s;
    if outer {
        if inner {
            see(r);
        } else {
            see(q);
        }
    } else {
        see(r);
    }
    s.clear();
}
