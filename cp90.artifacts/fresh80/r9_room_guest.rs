struct Room {
    number: u32,
    guest: String,
}

fn guest_of(room: &Room) -> &String {
    &room.guest
}

fn guest_mut(room: &mut Room) -> &mut String {
    &mut room.guest
}

fn main() {
    let mut room = Room { number: 12, guest: String::from("Mr Adler") };
    println!("Room {}: {}", room.number, guest_of(&room));

    let guest = guest_mut(&mut room);
    guest.push_str(" and family");

    let current = guest_of(&room);
    println!("Room {}: {}", room.number, current);
}
