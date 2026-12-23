fn main() {
    let mut seats: Vec<Option<String>> = vec![None, Some(String::from("Ida")), None];
    let guest = String::from("Bruno");

    let mut free = None;
    for (number, seat) in seats.iter().enumerate() {
        if seat.is_none() {
            free = Some(number);
            break;
        }
    }

    if let Some(number) = free {
        seats[number] = Some(guest);
        println!("Seat {} is taken now", number);
    } else {
        println!("Sorry, {}, no free seat", guest);
    }

    let left = seats[1].take();
    if let Some(name) = left {
        println!("{} went home", name);
    }
    println!("{:?}", seats);
}
