fn main() {
    let mut short = String::from("butterfly");
    let mut long = String::from("ant");
    if short.len() > long.len() {
        std::mem::swap(&mut short, &mut long);
    }
    let gap = long.len() - short.len();
    let winner = long;
    println!("{winner} by {gap}");
    long = short;
    println!("now {long}");
}
