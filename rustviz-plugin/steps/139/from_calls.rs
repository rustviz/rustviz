#![allow(unused)]

enum Mail {
    Letter(String, String),
    Empty,
}

fn get() -> Option<String> { Some(String::from("Ada")) }
fn mail() -> Mail { Mail::Empty }
fn answer() -> Result<String, String> { Ok(String::new()) }
fn empty() -> String { String::new() }
fn show(s: &String) {}
fn send(s: String) {}
fn send_both(a: String, b: String) {}

// The two releases of the private slot are on opposite legs.
fn by_reference() {
    if let Some(ref n) = get() {
        show(n);
    }
}

fn by_value() {
    if let Some(n) = get() {
        send(n);
    }
}

// Both successes take the only field of their variant.
fn letters() {
    match answer() {
        Ok(s) => send(s),
        Err(t) => show(&t),
    }
}

// The match result reaches `to` before any remaining body is dropped.
fn address() -> String {
    let to = match mail() {
        Mail::Letter(s, _) => s,
        Mail::Empty => empty(),
    };
    to
}

fn contents() {
    match mail() {
        Mail::Letter(to, ref body) => {
            show(&to);
            show(body);
        }
        Mail::Empty => (),
    }
}

// Removing the source dot must leave the intermediate balance visible.
fn both() {
    match mail() {
        Mail::Letter(to, body) => send_both(to, body),
        Mail::Empty => (),
    }
}

fn nested() {
    let value = if let Mail::Letter(a, _) = mail() {
        match mail() {
            Mail::Letter(_, b) => b,
            _ => a,
        }
    } else {
        empty()
    };
    send(value);
}

fn together() {
    send_both(
        match mail() { Mail::Letter(a, _) => a, _ => empty() },
        match mail() { Mail::Letter(b, _) => b, _ => empty() },
    );
}

fn mixed() {
    let value = match get() {
        Some(whole) => if let Some(t) = get() { t } else { whole },
        None => empty(),
    };
    send(value);
}

fn tail() -> String {
    match mail() {
        Mail::Letter(_, a) => a,
        _ => match mail() {
            Mail::Letter(b, _) => b,
            _ => empty(),
        },
    }
}

fn grouped() {
    if let Some(ref mut text) = (
        get()
    ) {
        text.clear();
        show(text);
    }
}
