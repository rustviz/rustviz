fn next(s: String) -> Option<String> { Some(s) }
fn run(a: bool, b: bool, s: String, t: String) -> Option<()> {
    if a {
        println!("{s}");
    } else if b {
        println!("a");
    } else {
        let u = next(t)?;
    }
    println!("{s}");
    Some(())
}
