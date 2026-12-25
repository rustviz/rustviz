// A return through the first ? still owns second. After take(second)
// neither the second ? nor a normal return owns it.
fn take(text: String) -> Result<String, ()> { Ok(text) }

fn main() -> Result<(), ()> {
    let first = String::new();
    let second = String::new();
    let a = take(first)?;
    let b = take(second)?;
    drop((a,b));
    Ok(())
}
