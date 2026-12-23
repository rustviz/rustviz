fn f(items: Vec<(String, i32, String)>) {
    for (left, count, ref right) in items {
        println!("{left} {count} {right}");
    }
}
