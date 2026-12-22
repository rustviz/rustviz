fn main() {
    let a = 3;
    let x = String::from("x");
    let y = String::from("y");
    let chosen = if a == 1 {
        x
    } else if a == 2 {
        y
    } else {
        String::from("many")
    };
    println!("{chosen}");
}
