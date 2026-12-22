// Fixed error[E0597]: `numbers` does not live long enough
fn main() {
    let rows = ["3 4", "9 1", "2 2"];
    let mut best = None;
    let mut high = 0;
    for (i, row) in rows.iter().enumerate() {
        let numbers: Vec<u32> = row.split(' ').map(|n| n.parse().unwrap()).collect();
        let sum = numbers.iter().sum();
        if sum > high {
            high = sum;
            best = Some(i);
        }
    }
    match best {
        Some(i) => println!("row {i}: {}", rows[i]),
        None => println!("no rows"),
    }
}
