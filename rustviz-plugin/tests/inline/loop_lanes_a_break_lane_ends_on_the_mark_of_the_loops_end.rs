fn main() {
    let mut seats = vec![1, 0, 1, 0];
    for seat in seats.iter_mut() {
        if *seat == 0 {
            *seat = 1;
            break;
        }
    }
    seats.push(0);
    println!("{seats:?}");
}
