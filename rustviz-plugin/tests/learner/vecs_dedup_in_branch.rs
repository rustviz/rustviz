fn main() {
    let mut visits = vec![3, 3, 5, 5, 5];
    let before = visits.len();
    if before > 3 {
        visits.dedup();
        println!("{} repeats", before - visits.len());
    }
    println!("{visits:?}");
}
