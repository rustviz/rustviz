struct Seat {
    guest: Option<String>,
}

fn main() {
    let mut seat = Seat {
        guest: Some(String::from("Clara")),
    };

    let guest = seat.guest.take();
    println!("seat is free: {}", seat.guest.is_none());

    if let Some(name) = guest {
        println!("{} is dancing", name);
        seat.guest = Some(name);
    }

    match &seat.guest {
        Some(name) => println!("{} sits down again", name),
        None => println!("nobody sits here"),
    }
}
