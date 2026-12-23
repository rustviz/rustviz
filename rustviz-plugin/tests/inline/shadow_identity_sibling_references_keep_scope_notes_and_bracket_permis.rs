fn f(a: i32, b: i32, flag: bool) {
    if flag {
        let r = &a;
        drop(*r);
    } else {
        let r = &b;
        drop(*r);
    }
}
