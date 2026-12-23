use std::collections::HashMap;

fn main() {
    let calls = vec!["Alice", "Bob", "Alice", "Carol", "Bob", "Alice"];
    let mut counts: HashMap<&str, i32> = HashMap::new();

    for name in &calls {
        let count = counts.entry(name).or_insert(0);
        *count += 1;
    }

    let mut best_name = "";
    let mut best_count = 0;
    for (name, count) in &counts {
        if *count > best_count {
            best_name = name;
            best_count = *count;
        }
    }

    println!("{} called {} times", best_name, best_count);
    println!("{} calls in total", calls.len());
}
