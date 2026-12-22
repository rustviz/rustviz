fn main() {
    let grid = [["a", "b"], ["c", "x"]];
    let mut found = None;
    'search: for (r, row) in grid.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if *cell == "x" {
                found = Some((r, c));
                break 'search;
            }
        }
        println!("row {r} done");
    }
    if let Some((r, c)) = found {
        println!("{r} {c}");
    }
}
