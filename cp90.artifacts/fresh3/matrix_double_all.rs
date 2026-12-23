fn main() {
    let mut grid = vec![vec![1, 2], vec![3, 4], vec![5, 6]];

    for row in grid.iter_mut() {
        for cell in row.iter_mut() {
            *cell *= 2;
        }
    }

    let mut total = 0;
    for row in &grid {
        let mut row_sum = 0;
        for cell in row {
            row_sum += cell;
        }
        println!("{:?} adds up to {}", row, row_sum);
        total += row_sum;
    }
    println!("Total: {}", total);
}
