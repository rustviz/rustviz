fn f(items: Vec<(String, i32)>) {
    for (s, n) in &items {
        println!("{s} {n}");
    }
    println!("{items:?}");
}
