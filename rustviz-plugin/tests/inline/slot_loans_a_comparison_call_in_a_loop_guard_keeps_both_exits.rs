fn run(items: &[(i32, i32)], ok: bool) -> i32 {
    let mut val = 0;
    for item in items {
        val += match item {
            (x, y) if ok && x > y => x,
            (_, y) => y,
        };
    }
    val
}
