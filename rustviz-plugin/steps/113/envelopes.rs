#![allow(unused)]

struct Entry {
    id: u8,
    name: String,
    text: String,
}

fn print(id: u8, name: &String) {}
fn send(s: String) {}
fn show(s: &String) {}

fn label(mut mail: Option<Entry>) {
    match mail {
        Some(Entry { id, name, ref mut text }) => {
            text.push('!');
            print(id, &name);
        }
        None => (),
    }
    mail = None;
}

fn decide(result: Result<String, String>) {
    let text = match result {
        Ok(name) => name,
        Err(reason) => reason,
    };
    send(text);
}

fn borrow(mail: Option<Entry>, other: String) {
    let best = match mail {
        Some(Entry { ref text, .. }) => text,
        None => &other,
    };
    show(best);
}

fn put_back(mut mail: Option<String>, other: Option<String>) {
    if let Some(text) = mail {
        mail = other;
        send(text);
    }
    let again = mail;
}

fn all(mail: Option<String>) {
    if let letter @ Some(_) = mail {
        let keep = letter;
    }
}
