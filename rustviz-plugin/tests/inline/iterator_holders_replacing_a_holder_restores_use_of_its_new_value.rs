fn f(mut data: Vec<i32>, more: Vec<i32>) {
    let mut it = data.iter();
    let mut x = it.next();
    data.push(4);
    it = more.iter();
    x = it.next();
    drop(x);
    drop(it);
}
