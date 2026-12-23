fn f(x: (String, String), k: bool) {
    let x = if k {
        let x = x;
        drop(x.0);
        x.1
    } else {
        let mut x = x;
        x.1.push('a');
        x.1
    };
    drop(x);
}
