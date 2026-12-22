fn load(name: &str) -> Result<String, String> {
    if name.ends_with(".txt") {
        Ok(format!("text of {name}"))
    } else {
        Err(format!("can't open {name}"))
    }
}

fn load_any(first: &str, backup: &str) -> Result<String, String> {
    let text = match load(first) {
        Ok(text) => text,
        Err(reason) => {
            println!("{reason}, trying {backup}");
            load(backup)?
        }
    };
    Ok(text.to_uppercase())
}

fn main() {
    println!("{:?}", load_any("a.txt", "b.txt"));
    println!("{:?}", load_any("a.doc", "b.txt"));
    println!("{:?}", load_any("a.doc", "b.doc"));
}
