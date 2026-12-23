struct Room {
    guests: Vec<String>,
    open: bool,
}

fn close_room(room: &mut Room) {
    if let Some(guest) = room.guests.last_mut() {
        guest.push_str(" (last)");
        if room.open {
            println!("{guest} closes the door");
        }
    }
    room.open = false;
}
