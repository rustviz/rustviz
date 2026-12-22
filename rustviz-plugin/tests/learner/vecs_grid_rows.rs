fn main() {
    let mut grid = vec![vec![0; 3]; 2];
    grid[0][1] = 5;
    let row = &mut grid[1];
    row[2] = 7;
    row.push(9);
    for row in &grid {
        for cell in row {
            print!("{cell} ");
        }
        println!();
    }
    let last = grid.pop();
    println!("{:?}", last);
}
