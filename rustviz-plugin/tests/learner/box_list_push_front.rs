enum List {
    Cons(i32, Box<List>),
    Nil,
}

impl List {
    fn push(self, value: i32) -> List {
        List::Cons(value, Box::new(self))
    }
    fn len(&self) -> usize {
        match self {
            List::Nil => 0,
            List::Cons(_, rest) => 1 + rest.len(),
        }
    }
}

fn main() {
    let mut list = List::Nil;
    for n in 1..4 {
        list = list.push(n);
    }
    println!("{}", list.len());
}
