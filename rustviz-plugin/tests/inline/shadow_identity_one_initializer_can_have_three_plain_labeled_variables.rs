fn f(k: bool) {
    let x = if k {
        let x = String::new();
        x
    } else {
        let mut x = String::new();
        x.push('e');
        x
    };
    drop(x);
}
