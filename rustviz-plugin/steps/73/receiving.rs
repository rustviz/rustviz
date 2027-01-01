#![allow(unused)]

struct Message {
    from: String,
    body: String,
}

impl Message {
    fn into_body(self) -> String {
        self.body
    }

    fn replace(mut self, text: String) -> Self {
        self.body = text;
        self
    }

    fn borrowed(&self) {
        let another = self;
    }

    fn lend(&mut self) {
        let r = &mut *self;
    }

    fn take(self: Box<Self>) {}

    fn new(from: String, body: String) -> Self {
        Self { from, body }
    }
}

trait Inspect {
    fn see(&self);
}

impl Inspect for Message {
    fn see(&self) {}
}

struct Group<T> {
    value: T,
}
impl<T> Group<T> {
    fn look(&self) {}
}

struct Number(u32);
impl Number {
    fn field(&self) -> u32 {
        self.0
    }
}

fn keep(msg: Message) -> Message {
    msg
}
