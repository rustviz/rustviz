fn longer<'a>(left: &'a str, right: &'a str) -> &'a str {
    if left.len() >= right.len() {
        left
    } else {
        right
    }
}

fn main() {
    let city = String::from("Rotterdam");
    let town = String::from("Delft");

    let winner = longer(&city, &town);
    println!("{} has the longer name", winner);

    let note = format!("{} and {}", city, town);
    println!("{}", note);
    println!("The winner is still {}", winner);
}
