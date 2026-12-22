use std::collections::HashSet;

fn main() {
    let mut tags: HashSet<String> = HashSet::new();
    let tag = String::from("rust");
    let copy = tag.clone();
    tags.insert(tag);
    if tags.contains(&copy) {
        let removed = tags.take(&copy);
        println!("{:?}", removed);
    }
    tags.insert(copy);
    println!("{}", tags.len());
}
