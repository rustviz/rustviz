fn f(mut v: Vec<i32>) {
    let mut it = v.iter_mut();
    while let Some(x) = it.next() { *x += 1; }
    let mut it2 = v.iter_mut();
    while let Some(y) = it2.next() { *y += 1; }
    drop(v);
}
