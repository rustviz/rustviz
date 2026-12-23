use std::mem;

struct Outbox {
    owner: String,
    messages: Vec<String>,
}

fn send_all(outbox: &mut Outbox) -> usize {
    let messages = mem::take(&mut outbox.messages);
    let mut sent = 0;
    for message in messages {
        println!("{} sends: {}", outbox.owner, message);
        sent += 1;
    }
    sent
}

fn main() {
    let mut outbox = Outbox {
        owner: String::from("Greta"),
        messages: vec![String::from("Hi!"), String::from("See you at six")],
    };

    let sent = send_all(&mut outbox);
    println!("Sent {}, {} left", sent, outbox.messages.len());
}
