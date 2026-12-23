fn main() {
    let grid = vec![
        vec!['.', '.', '#'],
        vec!['.', 'X', '.'],
        vec!['#', '.', '.'],
    ];
    let mut position = None;

    'rows: for (y, row) in grid.iter().enumerate() {
        for (x, cell) in row.iter().enumerate() {
            if *cell == 'X' {
                position = Some((x, y));
                break 'rows;
            }
        }
    }

    if let Some((x, y)) = position {
        println!("Treasure at column {}, row {}", x, y);
    } else {
        println!("No treasure in {} rows", grid.len());
    }
}
