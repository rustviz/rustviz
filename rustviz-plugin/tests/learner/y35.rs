struct Bag {
    items: Vec<String>,
    name: String,
}
impl Bag {
    fn pick(&mut self, k: bool) -> &mut String {
        if k {
            &mut self.name
        } else {
            &mut self.items[0]
        }
    }
}
fn main() {
    let mut b = Bag { items: vec![String::from("a")], name: String::from("bag") };
    let k = b.items.len() > 1;
    let s = b.pick(k);
    s.push('!');
    println!("{} {:?}", b.name, b.items);
}
