fn main() {
    let mut names = vec![String::from("Ann"), String::from("Bob")];
    let place = names.iter().position(|n| n == "Bob");
    let gone = match place {
        Some(i) => names.remove(i),
        None => String::from("nobody"),
    };
    println!("{gone} left");
    names.push(gone);
    println!("{:?}", names);
}
