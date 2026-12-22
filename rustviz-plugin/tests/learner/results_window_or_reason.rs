#[derive(Debug)]
struct Window {
    title: String,
    width: u32,
}

fn parse_width(text: &str) -> Result<u32, String> {
    match text.parse() {
        Ok(n) if n > 0 => Ok(n),
        Ok(_) => Err(String::from("width is zero")),
        Err(error) => Err(format!("{text}: {error}")),
    }
}

fn window(name: &str, size: &str) -> Result<Window, String> {
    let title = format!("{name} - editor");
    let width = parse_width(size)?;
    Ok(Window { title, width })
}

fn main() {
    let good = window("notes", "80");
    let bad = window("notes", "wide");
    println!("{good:?}");
    if let Err(reason) = bad {
        println!("{reason}");
    }
}
