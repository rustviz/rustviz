fn main() {
    let mut cup = Some(String::from("coffee"));
    for hour in 9..12 {
        match cup {
            Some(drink) => {
                println!("{hour}: drinking {drink}");
                cup = None;
            }
            None => {
                println!("{hour}: refill");
                cup = Some(String::from("tea"));
            }
        }
    }
    println!("{cup:?}");
}
