#[derive(Debug)]
struct Stack {
    items: Vec<u32>,
    limit: usize,
}

impl Stack {
    fn push(&mut self, item: u32) -> Result<(), String> {
        if self.items.len() >= self.limit {
            return Err(format!("stack is full, cannot push {}", item));
        }
        self.items.push(item);
        Ok(())
    }
}

fn fill(stack: &mut Stack) -> Result<(), String> {
    stack.push(10)?;
    stack.push(20)?;
    stack.push(30)?;
    Ok(())
}

fn main() {
    let mut stack = Stack {
        items: Vec::new(),
        limit: 2,
    };
    if let Err(message) = fill(&mut stack) {
        println!("{}", message);
    }
    println!("{:?}", stack);
}
