fn scan_vec(c: bool, s: &mut String) {
    let m = &mut *s;
    if c {
        println!("{}", s);
        let v = vec![10, 20];
        let mut j = 0;
        loop {
            println!("{}", v[j]);
            j = j.wrapping_add(1);
        }
    }
    m.push('a');
}
