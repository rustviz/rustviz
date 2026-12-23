fn main() {
    let mut open = vec![
        String::from("read a chapter"),
        String::from("fix the bike"),
        String::from("send the letter"),
    ];
    let mut done: Vec<String> = Vec::new();

    let task = open.remove(1);
    println!("Finished: {}", task);
    done.push(task);

    while let Some(task) = open.pop() {
        if task.starts_with("send") {
            done.push(task);
        } else {
            println!("Skipping {}", task);
        }
    }

    println!("Open: {}, done: {}", open.len(), done.len());
}
