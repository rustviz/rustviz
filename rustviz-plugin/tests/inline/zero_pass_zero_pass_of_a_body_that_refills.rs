fn kept(k: usize) {
    let mut v = String::from("a");
    for _ in 0..k {
        drop(v);
        v = String::from("b");
    }
}
