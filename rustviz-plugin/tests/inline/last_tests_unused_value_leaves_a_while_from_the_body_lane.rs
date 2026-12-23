fn wait(v: Vec<i32>, mut n: i32, m: i32) {
    while n == 1
        || n == m
    {
        n += v.len() as i32;
    }
    println!("{v:?}");
}
