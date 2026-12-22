#[derive(Debug)]
struct Link {
    word: String,
    next: Option<Box<Link>>,
}
impl Link {
    fn last(&mut self) -> &mut Link {
        match self.next {
            Some(ref mut next) => next.last(),
            None => self,
        }
    }
}
fn main() {
    let mut chain = Link { word: String::from("one"), next: None };
    for word in ["two", "three"] {
        let link = Link { word: word.to_string(), next: None };
        let tail = chain.last();
        tail.next = Some(Box::new(link));
    }
    println!("{} {:?}", chain.word, chain.next);
}
