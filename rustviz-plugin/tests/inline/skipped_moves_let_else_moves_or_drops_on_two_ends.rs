fn run(c: Option<i32>) {
    let t = (c, String::from("t"));
    let (Some(n), s) = t else { return };
    println!("{n} {s}");
}
