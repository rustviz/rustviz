fn main() {
    let mut seat = Some(String::from("Ann"));
    let guest = String::from("Ben");
    let left = seat.replace(guest);
    match left {
        Some(name) => println!("{name} left"),
        None => println!("seat was empty"),
    }
    let now = seat.as_ref();
    println!("{now:?}");
    seat = None;
    println!("{seat:?}");
}
