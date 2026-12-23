fn main() {
    let queue = vec![String::from("wash"), String::from("dry")];
    let mut done = Vec::new();
    for task in queue.iter() {
        done.push(task.as_str());
    }
    println!("{done:?}");
    let archive = queue;
    println!("{}", archive.len());
    done = vec!["none"];
    println!("{done:?}");
}
