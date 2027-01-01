fn main() {
    let mut title = String::from("Alice");
    let current = &title;
    let returned = true;
    let due = 3;

    if returned && !current.is_empty() {
        println!("Thanks for returning {current}.");
        title = String::new();
    } else if due == 0 || current.is_empty() {
        println!("Please check the loan.");
    }
    println!("Title on the account: {title}");
}
