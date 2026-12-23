struct Queue {
    waiting: Vec<String>,
    served: u32,
}

fn serve(queue: &mut Queue, limit: u32) {
    loop {
        let waiting = &mut queue.waiting;
        if waiting.is_empty() {
            break;
        }
        waiting.remove(0);
        queue.served += 1;
        if queue.served == limit {
            break;
        }
    }
}
