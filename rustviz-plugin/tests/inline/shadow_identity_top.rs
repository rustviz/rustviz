fn f(x: String, k: bool) {
    let x = if k {
        let x = x;
        x
    } else {
        let mut x = x.clone();
        x
    };
    drop(x);
}
