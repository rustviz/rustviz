fn main() {
    let password = String::from("open");
    let mut tries = 0;
    let opened = loop {
        if tries == 1 {
            break password;
        }
        tries += 1;
        if tries == 3 {
            break String::from("locked out");
        }
    };
    println!("{opened} after {tries}");
}
