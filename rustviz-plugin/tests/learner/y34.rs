struct Bag {
    items: Vec<String>,
}
impl Bag {
    fn first(&mut self) -> Option<&mut String> {
        self.items.first_mut()
    }
}
fn main() {
    let mut b = Bag { items: vec![String::from("a")] };
    let f = b.first();
    println!("asked");
    if let Some(s) = f {
        s.push('b');
    }
    println!("{:?}", b.items);
}
