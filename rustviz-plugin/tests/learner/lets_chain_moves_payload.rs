fn next_task(queue: &mut Vec<String>) -> Option<String> {
    queue.pop()
}
fn main() {
    let mut queue = vec![String::from("sleep"), String::from("eat")];
    let hungry = true;
    if hungry
        && let Some(task) = next_task(&mut queue)
        && task != "sleep"
    {
        println!("doing {task}");
        queue.push(task);
    }
    println!("{queue:?}");
}
