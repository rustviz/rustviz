fn main() {
    let mut visits = 10;
    let mut count_visit = move || {
        visits += 1;
        visits
    };
    count_visit();
    let inside = count_visit();
    visits += 100;
    println!("inside {inside}, outside {visits}");
}
