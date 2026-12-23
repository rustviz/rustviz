fn binary_search(items: &[i32], target: i32) -> Option<usize> {
    let mut low = 0;
    let mut high = items.len();
    while low < high {
        let middle = (low + high) / 2;
        let value = items[middle];
        if value == target {
            return Some(middle);
        } else if value < target {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    None
}

fn main() {
    let mut items = vec![31, 4, 15, 9, 26];
    items.sort();
    let position = binary_search(&items, 15);
    match position {
        Some(index) => println!("Found {} at {}", items[index], index),
        None => println!("Not found"),
    }
}
