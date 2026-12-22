fn first_long(groups: Vec<Vec<String>>, limit: usize) -> Option<String> {
    for group in groups {
        for word in group {
            if word.len() > limit {
                return Some(word);
            }
        }
    }
    None
}
fn main() {
    let groups = vec![vec![String::from("ox")], vec![String::from("zebra")]];
    let answer = first_long(groups, 3);
    println!("{answer:?}");
}
