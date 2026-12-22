struct Stack {
    top: Option<Box<Plate>>,
}

struct Plate {
    label: String,
    below: Option<Box<Plate>>,
}

impl Stack {
    fn push(&mut self, label: String) {
        let old = self.top.take();
        self.top = Some(Box::new(Plate { label, below: old }));
    }

    fn pop(&mut self) -> Option<String> {
        let plate = self.top.take()?;
        self.top = plate.below;
        Some(plate.label)
    }
}

fn main() {
    let mut stack = Stack { top: None };
    stack.push(String::from("blue"));
    if let Some(label) = stack.pop() {
        println!("{}", label);
    }
}
