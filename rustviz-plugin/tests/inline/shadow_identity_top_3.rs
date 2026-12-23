fn f(mut x: String) {
    let x = &mut x;
    x.clear();
    let x = &mut *x;
    x.push('b');
}
