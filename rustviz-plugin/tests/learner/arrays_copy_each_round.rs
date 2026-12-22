fn main() {
    let mut cells = [0, 0, 8, 0];
    for step in 0..2 {
        let old = cells;
        for (i, cell) in cells.iter_mut().enumerate() {
            let left = if i == 0 { 0 } else { old[i - 1] };
            *cell = (old[i] + left) / 2;
        }
        println!("{step}: {cells:?}");
        if cells == old {
            break;
        }
    }
    let (left, right) = cells.split_at(2);
    println!("{} {}", left.len(), right.contains(&2));
}
