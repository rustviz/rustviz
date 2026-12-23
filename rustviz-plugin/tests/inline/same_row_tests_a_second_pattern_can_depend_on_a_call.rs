pub fn accept(g: fn()->Option<u8>, j: Option<String>) {
    if let Some(n) = g() && let Some(s) = &j {
        println!("{n} {s}");
    }
}
