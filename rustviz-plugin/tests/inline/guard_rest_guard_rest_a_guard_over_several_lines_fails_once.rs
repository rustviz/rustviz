fn long(text: &String) {
    println!("{text}");
}

fn pick(name: Option<String>, all: bool) -> usize {
    match name {
        Some(n) if {
            long(&n);
            all
        } => n.len(),
        _ => 0,
    }
}

fn main() {
    println!("{}", pick(Some(String::from("Ada")), false));
}
