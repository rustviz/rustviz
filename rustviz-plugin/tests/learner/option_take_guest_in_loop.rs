// Fixed error[E0507]: cannot move out of `seat.guest` as enum variant `Some` which is behind a mutable reference
struct Seat {
    row: u32,
    guest: Option<String>,
}

fn clear_row(seats: &mut [Seat], row: u32) -> Vec<String> {
    let mut gone = Vec::new();
    for seat in seats.iter_mut() {
        if seat.row != row {
            continue;
        }
        if let Some(guest) = seat.guest.take() {
            gone.push(guest);
        }
    }
    gone
}

fn main() {
    let mut seats = vec![
        Seat { row: 1, guest: Some(String::from("Ana")) },
        Seat { row: 2, guest: Some(String::from("Bo")) },
    ];
    let gone = clear_row(&mut seats, 2);
    let taken = seats.iter().filter(|seat| seat.guest.is_some()).count();
    println!("{gone:?} left, {taken} seats taken");
}
