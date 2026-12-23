fn f_s1520_three() {
    let mut a = String::from("x");
    let m = &mut a;
    let n = 3;
    if n > 1 {
        if n > 2 {
            if n > 3 {
                a.push('a');
            } else {
                m.push('b');
            }
        } else {
            m.push('c');
        }
    } else {
        m.push('d');
    }
}
