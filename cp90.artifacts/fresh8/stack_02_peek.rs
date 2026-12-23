struct Stack {
    items: Vec<String>,
}

impl Stack {
    fn push(&mut self, item: String) {
        self.items.push(item);
    }

    fn peek(&self) -> Option<&String> {
        self.items.last()
    }
}

fn main() {
    let mut stack = Stack { items: vec![] };
    let plate = String::from("blue plate");
    stack.push(plate);
    stack.push(String::from("red plate"));

    let top = stack.peek();
    match top {
        Some(item) => println!("on top: {}", item),
        None => println!("the stack is empty"),
    }

    stack.push(String::from("green plate"));
    println!("{} plates", stack.items.len());
}
