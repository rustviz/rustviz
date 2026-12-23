fn main() {
    let mut visits = 0;
    let counter = &mut visits;
    *counter += 1;
    *counter += 1;
    println!("Counted so far: {}", counter);

    visits += 10;
    let report = &visits;
    if *report > 5 {
        println!("Busy day: {}", report);
    }
    println!("Visits: {}", visits);
}
