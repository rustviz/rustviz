fn f(mut v: Vec<i32>) {
    let mut it = v.iter_mut();
    let x = it.next();
    v.push(4);
}
