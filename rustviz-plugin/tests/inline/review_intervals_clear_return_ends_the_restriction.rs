fn f(s: &mut String) {
    let mut t = || {
        let n = s.len();
        s.clear();
    };
    t();
    s.push('a');
}
