struct Stack<T> {
    items: Vec<T>,
}

impl<T> Stack<T> {
    fn new() -> Self {
        Stack { items: Vec::new() }
    }

    fn push(&mut self, item: T) {
        self.items.push(item);
    }

    fn pop(&mut self) -> Option<T> {
        self.items.pop()
    }

    fn len(&self) -> usize {
        self.items.len()
    }
}

fn main() {
    let mut words = Stack::new();
    let hello = String::from("hello");
    words.push(hello);
    words.push(String::from("world"));
    let last = words.pop();
    println!("last: {:?}, left: {}", last, words.len());

    let mut numbers = Stack::new();
    numbers.push(3.5);
    println!("numbers: {}", numbers.len());
}
