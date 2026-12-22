fn main() {
    let mut selected: Option<String> = None;
    let choice = String::from("blue");
    let current = selected.insert(choice);
    current.push_str(" sky");
    println!("{current}");
    let previous = selected.replace(String::from("red"));
    if let Some(old) = previous {
        println!("was {old}");
    }
    println!("{selected:?}");
}
