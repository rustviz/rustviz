struct Inbox {
    messages: Vec<String>,
    read: usize,
}

impl Inbox {
    fn flush(&mut self) -> Vec<String> {
        let messages = std::mem::take(&mut self.messages);
        self.read += messages.len();
        messages
    }
}

fn main() {
    let mut inbox = Inbox { messages: vec![String::from("hi")], read: 0 };
    let batch = inbox.flush();
    inbox.messages.push(String::from("yo"));
    println!("{} {} {}", batch.len(), inbox.read, inbox.messages.len());
}
