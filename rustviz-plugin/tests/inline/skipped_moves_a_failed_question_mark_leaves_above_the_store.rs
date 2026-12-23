fn next() -> Option<String> { None }
fn run() -> Option<()> {
    let mut t = String::from("t");
    t = next()?;
    println!("{t}");
    Some(())
}
