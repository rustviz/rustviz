fn main() {
    let queue = vec![String::from("wash"), String::from("dry")];
    let mut done = Vec::new();
    let mut tasks = queue.iter();
    if let Some(first) = tasks.next() {
        done.push(first);
    }
    let left = tasks.len();
    println!("{left} left");
    for task in tasks {
        done.push(task);
    }
    println!("{done:?}");
    let archive = queue;
    println!("{}", archive.len());
}
