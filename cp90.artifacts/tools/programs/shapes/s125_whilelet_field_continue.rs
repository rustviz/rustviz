struct Inbox {
    unread: Vec<String>,
    read: Vec<String>,
}

fn read_all(inbox: &mut Inbox) {
    let read = &mut inbox.read;
    while let Some(mail) = inbox.unread.pop() {
        if mail.is_empty() {
            continue;
        }
        read.push(mail);
    }
    println!("{} read", inbox.read.len());
}
