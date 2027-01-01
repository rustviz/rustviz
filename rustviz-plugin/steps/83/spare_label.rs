fn label() -> String {
    String::from("Guest")
}

fn main() {
    let size = 8;
    let name = String::new();
    if name.is_empty() && label().len() <= size {
        let tag = label();
        println!("{tag}");
    } else if name.is_empty() || name.len() > size {
        println!("Please write a name by hand.");
    } else {
        println!("{name}");
    }
}
