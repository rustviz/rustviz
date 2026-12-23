fn load() -> Result<String, ()> { Ok(String::new()) }
fn consume(_v: String, _other: String) {}
fn run() -> Result<(), ()> {
    let value = String::from("fresh"); consume(value, load()?);
    Ok(())
}
