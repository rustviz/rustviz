struct Bus {
    seats: Vec<bool>,
    riders: u32,
}

fn board(bus: &mut Bus) {
    for seat in &mut bus.seats {
        if !*seat {
            *seat = true;
            bus.riders += 1;
            break;
        }
    }
    println!("{} riders", bus.riders);
}
