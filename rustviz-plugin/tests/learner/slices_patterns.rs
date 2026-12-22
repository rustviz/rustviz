fn describe(words: &[String]) -> String {
    match words {
        [] => String::from("nothing"),
        [one] => one.clone(),
        [first, .., last] => format!("{first} to {last}"),
    }
}

fn main() {
    let mut words = vec![String::from("a")];
    let one = describe(&words);
    words.push(String::from("z"));
    let two = describe(&words);
    println!("{one}, {two}");
}
