use std::collections::HashMap;

fn main() {
    let text = "the cat saw the dog";
    let mut counts: HashMap<&str, i32> = HashMap::new();
    for word in text.split(' ') {
        let count = counts.entry(word).or_insert(0);
        *count += 1;
    }
    let the = counts.get("the");
    if let Some(n) = the {
        println!("the: {n}");
    }
    counts.clear();
    println!("{}", counts.len());
}
