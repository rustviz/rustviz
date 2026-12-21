struct Holder {
    item: Option<String>,
}

impl Holder {
    fn item_mut(&mut self) -> Option<&mut String> {
        self.item.as_mut()
    }
}

fn main() {
    let mut holder = Holder {
        item: Some(String::from("hi")),
    };
    let len = holder.item_mut().map(|s| {
        s.push_str("!");
        s.len()
    });
    holder.item = None;
    println!("{:?}", len);
}
