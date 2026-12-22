#[derive(Debug)]
struct Trouble {
    reason: String,
}

impl From<String> for Trouble {
    fn from(reason: String) -> Self {
        Trouble { reason }
    }
}

fn check(name: String) -> Result<String, String> {
    if name.is_empty() { Err(name) } else { Ok(name) }
}

fn greet(name: String) -> Result<(), Trouble> {
    let name = check(name)?;
    println!("hi {name}");
    Ok(())
}

fn main() {
    if let Err(trouble) = greet(String::new()) {
        println!("{trouble:?}");
        return;
    }
    println!("done");
}
