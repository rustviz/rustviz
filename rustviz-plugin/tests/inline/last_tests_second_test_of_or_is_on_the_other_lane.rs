fn f(secret: String, n: usize, m: &str) {
    if n == 3
        || m == secret
    {
        println!("yes {secret}");
    } else {
        println!("no");
    }
    println!("{secret}");
}
