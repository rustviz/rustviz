fn main() {
    let a = 3;
    let chosen;
    if a == 1 {
        chosen = String::from("one");
    } else if a == 2 {
        chosen = String::from("two");
    } else {
        chosen = String::from("many");
    }
    println!("{chosen}");
}
