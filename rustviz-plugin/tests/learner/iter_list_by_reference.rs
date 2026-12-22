struct Node {
    name: String,
    next: Option<Box<Node>>,
}
struct Iter<'a> {
    at: Option<&'a Node>,
}
impl<'a> Iterator for Iter<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        let node = self.at?;
        self.at = node.next.as_deref();
        Some(&node.name)
    }
}
fn main() {
    let tail = Node { name: String::from("caboose"), next: None };
    let train = Node { name: String::from("engine"), next: Some(Box::new(tail)) };
    let cars = Iter { at: Some(&train) };
    for name in cars {
        println!("{name}");
    }
    println!("{}", train.name);
}
