fn f(mut a: String, mut b: String, c: bool) {
    if c {
        let ref mut r = a;
        r.clear();
    } else {
        let mut r = &mut b;
        r.push('b');
        r = &mut a;
        r.clear();
    }
}
