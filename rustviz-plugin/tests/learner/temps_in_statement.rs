fn main() {
    let name = String::from(" Grace Hopper ");
    let first = name.trim().split(' ').next().unwrap_or("nobody");
    let shout = first.to_uppercase();
    let size = String::from("temporary").len();
    if size > first.len() {
        println!("{} is short", first);
    }
    drop(name);
    println!("{}", shout);
}
