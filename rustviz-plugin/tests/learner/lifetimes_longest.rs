fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.len() >= b.len() { a } else { b }
}

fn main() {
    let first = String::from("lighthouse");
    let mut best = "";
    {
        let second = String::from("light");
        let winner = longest(&first, &second);
        println!("winner {}", winner);
    }
    for word in ["a", "bcd"] {
        best = longest(best, word);
    }
    drop(first);
    println!("{}", best);
}
