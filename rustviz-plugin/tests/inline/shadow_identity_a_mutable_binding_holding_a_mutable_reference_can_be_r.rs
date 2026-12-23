fn f(mut x: String, mut other: String) {
    let mut x = &mut x;
    x.clear();
    x = &mut other;
    x.push('b');
}
