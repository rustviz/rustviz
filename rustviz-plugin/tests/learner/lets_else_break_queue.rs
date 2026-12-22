fn main() {
    let mut queue = vec![String::from("last"), String::from("first")];
    let mut handled = Vec::new();
    loop {
        let Some(job) = queue.pop() else {
            println!("queue is empty");
            break;
        };
        println!("doing {job}");
        handled.push(job);
    }
    println!("{handled:?}");
}
