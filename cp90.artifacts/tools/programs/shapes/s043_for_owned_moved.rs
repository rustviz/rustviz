fn main() {
    let guests = vec![String::from("Ida"), String::from("Jon")];
    let mut badges = Vec::new();
    for guest in guests {
        let badge = format!("* {guest} *");
        badges.push(badge);
    }
    println!("{badges:?}");
}
