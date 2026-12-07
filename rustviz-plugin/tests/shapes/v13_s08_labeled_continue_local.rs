// shape: loops: continue 'rows from an inner for loop with an owned local.
// Found by ver13 (probes/shapes/s08_labeled_continue_local.rs); class CR15.
fn main() {
    let grid = vec![vec![1, 2], vec![3, 4]];
    'rows: for row in &grid {
        let label = String::from("row");
        for x in row {
            if *x == 2 {
                continue 'rows;
            }
            println!("{label} {x}");
        }
    }
}
