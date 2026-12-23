struct Shelf {
    names: Vec<String>,
}

impl Shelf {
    fn slot(&mut self, name: &str) -> &mut String {
        if let Some(i) = self.names.iter().position(|n| n == name) {
            return &mut self.names[i];
        }
        self.names.push(name.to_string());
        self.names.last_mut().unwrap()
    }
}

fn main() {
    let mut shelf = Shelf { names: vec![] };
    shelf.slot("a").push('!');
}
