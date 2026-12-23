fn name() -> Option<String> {
    Some(String::from("Ada"))
}

fn main() {
    match name() {
        Some(n) if n.len() > 3 => println!("{n}"),
        _ => {}
    }
}
