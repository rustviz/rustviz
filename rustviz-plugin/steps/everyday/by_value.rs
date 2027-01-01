struct Letter(String);

trait SendTo {
    fn send(self, address: &String) -> String;
}

impl SendTo for Letter {
    fn send(self, address: &String) -> String {
        self.0
    }
}

impl SendTo for &String {
    fn send(self, address: &String) -> String {
        self.clone()
    }
}

impl Letter {
    fn open(self: Box<Self>) -> String {
        self.0
    }
}

fn deliver(note: Letter, address: String) -> String {
    note.send(&address)
}

fn borrowed(s: String, address: String) -> String {
    s.send(&address)
}

fn already(s: &String, address: String) -> String {
    s.send(&address)
}

fn boxed(note: Box<Letter>) -> String {
    note.open()
}

fn implicit(item: &Option<i32>) -> i32 {
    item.unwrap_or(4)
}

fn direct(item: Option<i32>) -> i32 {
    item.unwrap_or(4)
}
