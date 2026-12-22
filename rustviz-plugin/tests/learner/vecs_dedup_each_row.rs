fn main() {
    let mut rows = vec![vec![1, 1, 2], vec![4, 4]];
    for row in &mut rows {
        row.dedup();
        if row.len() == 1 {
            println!("only {}", row[0]);
        }
    }
    println!("{}", rows.len());
}
