fn clean(grid: &mut Vec<Vec<i32>>, removed: &mut u32) {
    'rows: for row in grid.iter_mut() {
        for cell in row.iter_mut() {
            if *cell < 0 {
                *cell = 0;
                *removed += 1;
                continue 'rows;
            }
        }
        row.push(1);
    }
    println!("{removed} removed");
}
