fn main() {
    let parcel = Some(String::from("glass vase"));
    let mut fragile = Vec::new();
    let mut normal = Vec::new();
    match parcel {
        Some(name) if name.contains("glass") => fragile.push(name),
        Some(name) => normal.push(name),
        None => println!("nothing"),
    }
    println!("{fragile:?} {normal:?}");
}
