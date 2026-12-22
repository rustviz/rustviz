struct Desk {
    note: Option<String>,
}
impl Desk {
    fn grab(&mut self) -> Option<String> {
        self.note.take()
    }
}
fn main() {
    let mut desk = Desk { note: Some(String::from("call mum")) };
    let first = desk.grab();
    let second = desk.grab();
    if let Some(text) = first {
        println!("{text}");
    }
    println!("{}", second.is_none());
    desk.note = Some(String::from("done"));
}
