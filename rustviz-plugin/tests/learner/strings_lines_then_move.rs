// Fixed error[E0505]: cannot move out of `letter` because it is borrowed
fn main() {
    let letter = String::from("Dear Ida,\nthanks!\nBo");
    let mut lines = letter.lines();
    let greeting = lines.next().unwrap_or("Hello,");
    match lines.last() {
        Some(name) => println!("{greeting} signed {name}"),
        None => println!("only {greeting}"),
    }
    let posted = letter;
    println!("{} bytes posted", posted.len());
}
