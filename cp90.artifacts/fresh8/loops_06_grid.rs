fn main() {
    let mut grid = vec![vec![0; 3]; 2];

    for row in 0..grid.len() {
        for column in 0..grid[row].len() {
            grid[row][column] = row * 10 + column;
        }
    }

    let mut total = 0;
    for row in &grid {
        for cell in row {
            print!("{:3}", cell);
            total += cell;
        }
        println!();
    }
    println!("total: {}", total);
}
