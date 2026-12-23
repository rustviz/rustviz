fn find_seat(rows: &[Vec<bool>]) -> Option<(usize, usize)> {
    let mut seat = None;
    'rows: for (r, row) in rows.iter().enumerate() {
        for (s, taken) in row.iter().enumerate() {
            if !*taken {
                seat = Some((r, s));
                break 'rows;
            }
        }
    }
    seat
}

fn main() {
    let rows = vec![vec![true, true], vec![true, false]];
    if let Some((row, number)) = find_seat(&rows) {
        println!("Row {}, seat {}", row + 1, number + 1);
    } else {
        println!("All {} rows are full", rows.len());
    }
}
