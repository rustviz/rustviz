fn main() {
    let mut grid = [[0, 1, 0], [1, 1, 0]];
    let mut alive = 0;
    for row in &grid {
        for cell in row {
            if *cell == 1 {
                alive += 1;
            }
        }
    }
    grid[0][2] = alive;
    let last = &mut grid[1];
    last[0] = 0;
    println!("{last:?}");
    println!("{grid:?} {alive}");
}
