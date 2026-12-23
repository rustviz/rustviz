fn f(xs: &mut Vec<i32>) {
    for y in &mut *xs { *y += 1; }
    xs.push(2);
}
