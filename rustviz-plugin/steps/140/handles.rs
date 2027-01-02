#![allow(unused)]

enum Ticket {
    Named { name: String, id: u32 },
    Number(u32),
    Empty,
}
impl Drop for Ticket {
    fn drop(&mut self) {}
}
struct Note { id: u8 }
impl Drop for Note {
    fn drop(&mut self) {}
}
struct Message { from: String, body: String }
impl Drop for Message {
    fn drop(&mut self) { self.body.clear(); }
}
enum Mail { Letter(String, Message), Receipt(String, Note), No }
fn issue() -> Ticket { Ticket::Empty }
fn get() -> Mail { Mail::No }
fn use_ticket(t: Ticket) {}
fn send(s: String) {}
fn id(n: u32) {}
fn view(n: &String) {}
fn show(n: u8) {}

fn look(t: Ticket) {
    match t {
        Ticket::Named { ref name, id: n } => {
            view(name);
            id(n);
        }
        Ticket::Number(n) => id(n),
        Ticket::Empty => (),
    }
}

fn renew(mut t: Ticket, fresh: Ticket) {
    if let Ticket::Named { ref mut name, .. } = t {
        name.push('!');
    }
    t = fresh;
}

fn result() {
    if let Ticket::Named { ref name, .. } = issue() {
        view(name);
    }
}

fn empty() {
    let x = Ticket::Empty;
}

fn borrow(mut t: Ticket) {
    match &mut t {
        Ticket::Named { name, .. } => name.push('!'),
        _ => (),
    }
    use_ticket(t);
}

fn other(t: Ticket) {
    match t {
        Ticket::Empty => (),
        ticket => use_ticket(ticket),
    }
}

fn title(m: Mail) {
    if let Mail::Letter(name, Message { ref from, .. }) = m {
        send(name);
        view(from);
    }
}

fn both(m: Mail) {
    match m {
        Mail::Letter(name, Message { ref from, .. }) => {
            view(from);
            send(name);
        }
        Mail::Receipt(name, Note { id }) => {
            show(id);
            send(name);
        }
        Mail::No => (),
    }
}

fn reopen(mut m: Mail, n: Mail) {
    if let Mail::Letter(name, _) = m {
        send(name);
    }
    m = n;
}

fn address() -> String {
    match get() {
        Mail::Letter(name, _) => name,
        _ => String::new(),
    }
}

fn again(m: Option<Ticket>) {
    if let Some(t) = m {
        use_ticket(t);
    }
}

fn double(mut m: Mail) {
    if let Mail::Letter(name, Message { ref mut from, ref body }) = m {
        view(body);
        from.push('!');
        send(name);
    }
}

fn yes() {
    if let Ticket::Number(n) = issue() {
        id(n);
    }
}

fn skip() {
    if let Ticket::Empty = issue() {
    }
}
