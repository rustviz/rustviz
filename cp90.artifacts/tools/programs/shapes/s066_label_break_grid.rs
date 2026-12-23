fn main() {
    let grid = vec![vec![1, 2], vec![3, 4], vec![5, 6]];
    let mut found = (0, 0);
    'rows: for (y, row) in grid.iter().enumerate() {
        for (x, cell) in row.iter().enumerate() {
            if *cell == 4 {
                found = (x, y);
                break 'rows;
            }
        }
    }
    println!("{found:?} in {} rows", grid.len());
}
