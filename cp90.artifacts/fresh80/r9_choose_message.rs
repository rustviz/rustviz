fn choose<'a>(formal: bool, polite: &'a String, casual: &'a String) -> &'a String {
    if formal {
        return polite;
    }
    casual
}

fn main() {
    let polite = String::from("Good morning");
    let casual = String::from("Hey");

    let message = choose(true, &polite, &casual);
    println!("{}", message);

    let other = choose(false, &polite, &casual);
    println!("{}", other);

    drop(polite);
    println!("Only {} remains", casual);
}
