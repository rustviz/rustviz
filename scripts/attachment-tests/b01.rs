fn main() {
    let names = vec![String::from("a"), String::from("b")];
    let first = match names.first() {
        Some(n) if n.len() > 3 => n.clone(),
        Some(n) => {
            let t = n.clone();
            t + "!"
        }
        None => String::new(),
    };
    let rest = names;
    println!("{} {}", first, rest.len());
}
