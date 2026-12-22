use std::collections::HashMap;

fn main() {
    let mut debts = HashMap::from([("Ann", 5), ("Bob", 7)]);
    let mut cash = 6;
    for debt in debts.values_mut() {
        if *debt > cash {
            break;
        }
        cash -= *debt;
        *debt = 0;
    }
    println!("{cash} {}", debts.len());
}
