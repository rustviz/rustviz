fn choose<T>(b: Box<T>, take: bool) {
    if take {
        drop(*b);
    }
}
fn unpack<T>(item: Box<T>) {
    let t = *item;
    drop(t);
}
