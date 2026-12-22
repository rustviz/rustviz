use std::collections::VecDeque;

fn main() {
    let mut queue = VecDeque::new();
    queue.push_back(String::from("wash"));
    queue.push_back(String::from("dry"));
    while let Some(task) = queue.pop_front() {
        if task == "wash" {
            queue.push_back(String::from("iron"));
            continue;
        }
        println!("{task}");
    }
    println!("{}", queue.is_empty());
}
