fn main() {
    let a = 3;
    let name = String::from("x");
    let chosen = if a == 1 {
        name
    } else if a == 2 {
        String::from("two")
    } else {
        String::from("many")
    };
    println!("{chosen}");
}
