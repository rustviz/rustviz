fn main() {
    let a = 3;
    let chosen = if a == 1 {
        String::from("one")
    } else if a == 2 {
        String::from("two")
    } else {
        String::from("many")
    };
    println!("{chosen}");
}
