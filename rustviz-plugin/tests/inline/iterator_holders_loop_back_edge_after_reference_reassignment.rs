pub fn f(a: &mut String, b: &mut String, v: Vec<bool>) {
    let mut r = &mut *a;
    for flag in v {
        r.clear();
        if flag {
            r = &mut *b;
            continue;
        }
        r = &mut *a;
    }
    r.clear();
    a.clear();
    b.clear();
}
