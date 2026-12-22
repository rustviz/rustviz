fn main() {
    let mut done = Vec::new();
    let mut later = Vec::new();
    let tasks = vec![String::from("wash"), String::from("write report")];
    for task in tasks {
        let list = if task.len() < 6 {
            &mut done
        } else {
            &mut later
        };
        list.push(task);
    }
    println!("{done:?} {later:?}");
}
