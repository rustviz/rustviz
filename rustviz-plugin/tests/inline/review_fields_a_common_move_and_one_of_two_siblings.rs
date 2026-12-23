fn f(mut a: (String,String,String), c: bool) {
    let x = a.0;
    let y = a.1;
    if c {
        a.0 = y;
        a.1 = x;
    } else {
        a.0 = x;
    }
    drop(a.0);
}
