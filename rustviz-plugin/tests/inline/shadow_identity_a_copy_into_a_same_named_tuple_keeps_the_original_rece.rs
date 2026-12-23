fn f(x: String, yes: bool) {
    let temp = String::new();
    let x = if yes {
        let x = &x;
        (x, 0)
    } else {
        let x = 2;
        (&temp, x)
    };
    drop(x);
}
