#![allow(unused)]

#[repr(i16)]
enum Mail {
    Empty = -8,
    Letter { to: String, title: String, number: usize } = 2,
    Draft(String, String) = 8,
}

use Mail::Draft as Plan;

fn send(s: String) {}
fn show(s: &String) {}
fn record(k: usize) {}

fn open(mut mail: Mail) {
    match mail {
        Mail::Letter { to, ref title, number } => {
            show(title);
            send(to);
            record(number);
        }
        Plan(text, _) => send(text),
        Mail::Empty => (),
    }
    mail = Mail::Empty;
}

fn forwards(mut mail: Mail) {
    if let Mail::Letter { title: ref mut t, .. } = mail {
        t.clear();
    }
}

fn dots(mail: Mail) {
    match mail {
        Plan(.., last) => send(last),
        _ => (),
    }
}

enum Quote {
    Written(String),
}

fn single(q: Quote) {
    let Quote::Written(s) = q;
    send(s);
}
