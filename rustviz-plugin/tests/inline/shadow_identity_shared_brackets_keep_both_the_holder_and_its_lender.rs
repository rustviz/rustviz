fn f(flag: bool) {
    if flag {
        let a = 1;
        let r = &a;
        drop(*r);
    } else {
        let a = 2;
        let r = &a;
        drop(*r);
    }
}
