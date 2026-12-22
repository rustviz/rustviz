fn main() {
    let names = vec![String::from("ann"), String::from("bo")];
    let mut short = &names[0];
    for n in &names {
        if n.len() < short.len() {
            short = n;
            break;
        }
    }
    println!("{short}");
    drop(names);
}
