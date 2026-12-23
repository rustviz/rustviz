fn last_clean(rows: Vec<Vec<i32>>) -> Vec<i32> {
    let mut last = Vec::new();
    'rows: for row in rows {
        for number in &row {
            if *number < 0 {
                continue 'rows;
            }
        }
        last = row;
    }
    println!("{last:?}");
    last
}
