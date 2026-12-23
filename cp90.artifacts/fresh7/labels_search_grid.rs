fn main() {
    let grid = vec![
        vec!['.', '.', '#'],
        vec!['.', 'X', '.'],
        vec!['#', '.', '.'],
    ];
    let mut steps = 0;

    'rows: for (y, row) in grid.iter().enumerate() {
        for (x, cell) in row.iter().enumerate() {
            steps += 1;
            if *cell == '#' {
                println!("Wall in row {}, skipping the rest", y);
                continue 'rows;
            }
            if *cell == 'X' {
                println!("Treasure at ({}, {})", x, y);
                break 'rows;
            }
        }
    }

    println!("Looked at {} cells", steps);
}
