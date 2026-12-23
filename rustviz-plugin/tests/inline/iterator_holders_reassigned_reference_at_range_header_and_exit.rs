pub fn f(mut a: String, mut b: String, path: Vec<(bool, bool)>) {
    let mut r = &mut a;
    for (swap, again) in path {
        r.clear();
        if swap {
            r = &mut b;
            continue;
        }
        r = &mut a;
        if again { r = &mut b; }
    }
    r.clear();
}
