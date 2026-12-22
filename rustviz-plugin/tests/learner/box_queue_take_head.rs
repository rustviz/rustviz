struct Node {
    job: String,
    next: Option<Box<Node>>,
}
struct Queue {
    head: Option<Box<Node>>,
}
impl Queue {
    fn next_job(&mut self) -> Option<String> {
        let node = self.head.take()?;
        let Node { job, next } = *node;
        self.head = next;
        Some(job)
    }
}
fn main() {
    let last = Box::new(Node { job: String::from("sleep"), next: None });
    let first = Node { job: String::from("eat"), next: Some(last) };
    let mut queue = Queue { head: Some(Box::new(first)) };
    let mut done = Vec::new();
    while let Some(job) = queue.next_job() {
        if job == "sleep" {
            break;
        }
        done.push(job);
    }
    println!("{done:?} {}", queue.head.is_none());
}
