fn find(grid: &[Vec<char>], wanted: char) -> Option<(usize, usize)> {
    for (y, row) in grid.iter().enumerate() {
        for (x, cell) in row.iter().enumerate() {
            if *cell == wanted {
                return Some((x, y));
            }
        }
    }
    None
}

fn main() {
    let mut grid = vec![vec!['.'; 4]; 3];
    grid[1][2] = 'P';

    if let Some((x, y)) = find(&grid, 'P') {
        println!("Player at {}, {}", x, y);
        grid[y][x] = '.';
        grid[y][x + 1] = 'P';
    }

    for row in &grid {
        let line: String = row.iter().collect();
        println!("{}", line);
    }
}
