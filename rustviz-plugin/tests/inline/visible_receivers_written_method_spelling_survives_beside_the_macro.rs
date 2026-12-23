pub fn must_use(i: u32) -> String { format!("{i}") }
pub fn f(n: u32) {
    let printed: &str = &must_use(n);
    let actual: &str = &format!("item {n}");
    println!("{actual} {printed}");
}
