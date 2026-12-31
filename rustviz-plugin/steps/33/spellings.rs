#![allow(unused)]

struct Label(String);
impl Label {
    fn wrap(text: String) -> Self { Self(text) }
}

struct Ticket { tag: Label, count: u8 }
impl Ticket {
    fn make(tag: Label, count: u8) -> Self { Self { tag, count } }
}

struct End;
impl End {
    fn finish() -> Self { Self }
}

fn pack(text: String, n: u8) {
    let a = Label::wrap(text);
    let b = Ticket::make(a, n);
    let c = End::finish();
}
