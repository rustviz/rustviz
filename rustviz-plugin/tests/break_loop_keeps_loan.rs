fn main() {
    let grid = vec![vec![3, 1, 4], vec![1, 5, 9], vec![2, 6, 5]];
    let wanted = 5;
    let mut place = None;
    'search: for (row, line) in grid.iter().enumerate() {
        for (col, value) in line.iter().enumerate() {
            if *value == wanted {
                place = Some((row, col));
                break 'search;
            }
        }
    }
    println!("{place:?} in {} rows", grid.len());

    let names = vec![String::from("Ann"), String::from("Bo")];
    let mut short = String::new();
    for name in names.iter() {
        if name.len() < 3 {
            short.push_str(name);
            break;
        }
    }
    println!("{short} {names:?}");
}
