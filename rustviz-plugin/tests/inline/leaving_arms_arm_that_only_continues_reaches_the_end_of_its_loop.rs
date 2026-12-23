fn f(c: bool) {
    let s = String::from("a");
    for _ in 0..3 {
        if c {
            continue;
        }
        drop(s);
        break;
    }
}
