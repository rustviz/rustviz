fn moves_then_breaks(n: u32, c: bool) {
    let s = String::from("a");
    for _ in 0..n {
        if c {
            continue;
        }
        drop(s);
        break;
    }
}
