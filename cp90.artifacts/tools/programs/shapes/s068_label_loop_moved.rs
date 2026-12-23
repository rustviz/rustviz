fn main() {
    let mut boxes = vec![vec![String::from("pen")], vec![String::from("key")]];
    let mut found = Vec::new();
    'search: while let Some(items) = boxes.pop() {
        for item in items {
            if item == "key" {
                found.push(item);
                break 'search;
            }
        }
    }
    println!("{found:?}");
}
