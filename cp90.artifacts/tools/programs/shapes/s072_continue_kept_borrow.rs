fn main() {
    let names = vec![String::from("Ed"), String::from("Al"), String::from("Bea")];
    let mut smallest = &names[0];
    for name in &names {
        if name >= smallest {
            continue;
        }
        smallest = name;
    }
    println!("{smallest}");
}
