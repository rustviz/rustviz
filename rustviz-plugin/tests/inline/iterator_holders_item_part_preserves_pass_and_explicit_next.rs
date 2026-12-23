fn f(mut pairs: impl Iterator<Item = (String, i32)>) {
    while let Some((s, n)) = pairs.next() {
        println!("{s} {n}");
    }
    let (s, n) = (String::new(), 7);
    println!("{s} {n}");
}
