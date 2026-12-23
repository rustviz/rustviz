fn main() {
    let mut count = 4;
    let health = &count;
    let mut tries = 0;
    loop {
        if *health > 3 {
            println!("fit");
            break;
        }
        tries += *health;
    }
    count += tries;
    println!("{count}");
}
