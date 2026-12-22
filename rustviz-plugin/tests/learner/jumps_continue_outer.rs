fn main() {
    let rows = vec![vec![1, 2], vec![3, -1, 4], vec![5]];
    let mut good = Vec::new();
    'rows: for row in rows {
        for n in &row {
            if *n < 0 {
                println!("bad row {row:?}");
                continue 'rows;
            }
        }
        good.push(row);
    }
    println!("{good:?}");
}
