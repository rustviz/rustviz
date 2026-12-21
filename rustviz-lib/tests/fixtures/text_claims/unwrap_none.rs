fn unwrap_none(c: bool, o: Option<usize>, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        o.unwrap();
        loop {}
    }
    m.push('a');
}
