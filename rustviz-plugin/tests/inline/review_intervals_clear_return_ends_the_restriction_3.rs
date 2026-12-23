fn f(mut v: Vec<usize>, c: bool) {
    v.push(
        if c {
            v.len()
        } else {
            v.capacity()
        }
    );
    v.clear();
}
