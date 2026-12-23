fn find_negative(rows: &[Vec<i32>]) -> Option<usize> {
    let mut place = None;
    'rows: for (index, row) in rows.iter().enumerate() {
        for number in row {
            if *number < 0 {
                place = Some(index);
                break 'rows;
            }
        }
    }
    println!("{place:?}");
    place
}
