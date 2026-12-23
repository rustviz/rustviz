fn finish(current: &mut Option<String>, done: &mut Vec<String>) {
    if let Some(task) = current.take() {
        done.push(task);
        return;
    }
    println!("nothing to finish");
}
