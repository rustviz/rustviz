fn f(mut n: &mut String) {
    let x = &mut n;
    let mut t = || {
        x.push('x');
    };
    t();
    n.clear();
}
