fn longer<'a>(left: &'a str, right: &'a str) -> &'a str {
    if left.len() >= right.len() {
        left
    } else {
        right
    }
}

fn main() {
    let first = String::from("umbrella");
    let winner;
    {
        let second = "tree";
        winner = longer(&first, second);
        println!("inside: {winner}");
    }
    println!("outside: {winner}");
    drop(first);
}
