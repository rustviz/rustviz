fn index_vec(c: bool, i: usize, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        let a = vec![0];
        println!("{}", a[i]);
        loop {}
    }
    m.push('a');
}
