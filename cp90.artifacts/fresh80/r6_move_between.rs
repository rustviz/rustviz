fn main() {
    let mut waiting = vec![
        String::from("wash"),
        String::from("dry"),
        String::from("fold"),
    ];
    let mut done = Vec::new();

    while !waiting.is_empty() {
        let task = waiting.remove(0);
        println!("Doing: {}", task);
        done.push(task);
    }

    println!("Finished {} tasks", done.len());
    println!("Last one: {:?}", done.last());
}
