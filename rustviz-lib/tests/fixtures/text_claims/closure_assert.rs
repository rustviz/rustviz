fn closure_assert(c: bool, i: usize, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        let f = || assert!(i == 0);
        f();
        loop {}
    }
    m.push('a');
}
