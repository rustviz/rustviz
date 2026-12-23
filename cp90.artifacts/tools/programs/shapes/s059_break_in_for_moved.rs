fn main() {
    let names = vec![String::from("Uma"), String::from("Vik"), String::from("Wes")];
    let mut chosen = String::from("nobody");
    for name in names {
        if name.starts_with('V') {
            chosen = name;
            break;
        }
    }
    println!("{chosen}");
}
