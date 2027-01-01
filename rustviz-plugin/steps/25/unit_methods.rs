#![allow(unused)]
fn done(value: ()) {}

fn nested(mut v: Vec<u8>) {
    {
        v.push(0)
    }
}

fn write(c: bool, mut s: String) {
    if c {
        s.push_str("!")
    }
}

fn unpack(message: Option<String>) {
    match message {
        Some(text) => (),
        None => (),
    }
}

fn argument(c: bool, mut v: Vec<u8>) {
    if c {
        done({
            v.push(1)
        });
    }
    let after = v;
}
