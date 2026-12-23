fn main() {
    let score = Some(87);
    let name = String::from("Lea");
    match &score {
        Some(points) if *points > 80 => println!("{name} passed well"),
        Some(points) => println!("{name} got {points}"),
        None => println!("{name} was absent"),
    }
    println!("{score:?}");
}
