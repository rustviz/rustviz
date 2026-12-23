fn seat(wish: Option<u32>, free: u32) -> Option<u32> {
    let mut seat = wish;
    if seat.is_none() {
        seat = Some(free);
    } else if seat == Some(13) {
        seat = None;
    } else {
        println!("wish granted");
    }
    println!("{seat:?}");
    seat
}
