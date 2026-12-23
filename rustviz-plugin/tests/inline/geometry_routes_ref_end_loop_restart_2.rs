pub fn f(mut a: String, mut b: String, v: Vec<bool>) {
    let mut r = &mut a;
    for swap in v {
        r.push('?');
        if swap {
            r = &mut b;
            continue;
        }
        r = &mut a;
    }
    r.clear();
}
