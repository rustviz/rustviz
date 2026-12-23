fn main() {
    let a = 3;
    let w = String::from("w");
    let x = String::from("x");
    let y = String::from("y");
    let z = String::from("z");
    let chosen = if a == 1 {
        w
    } else if a == 2 {
        x
    } else if a == 3 {
        y
    } else {
        z
    };
    println!("{chosen}");
}
