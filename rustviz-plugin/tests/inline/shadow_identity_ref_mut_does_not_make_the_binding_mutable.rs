fn f(x: i32, mut y: i32) {
    let ref mut x = y;
    *x += 2;
}
