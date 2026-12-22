use std::collections::BTreeMap;

fn main() {
    let mut tasks = BTreeMap::new();
    tasks.insert(2, String::from("cook"));
    tasks.insert(1, String::from("shop"));
    tasks.insert(9, String::from("nap"));
    let mut done = Vec::new();
    while let Some((priority, task)) = tasks.pop_first() {
        if priority > 5 {
            tasks.insert(priority, task);
            break;
        }
        done.push(task);
    }
    println!("{done:?} then {tasks:?}");
}
