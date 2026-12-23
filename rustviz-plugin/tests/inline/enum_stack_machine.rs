enum Instruction {
    Push(i32),
    Add,
    Multiply,
}

fn run(program: &[Instruction]) -> Option<i32> {
    let mut stack = Vec::new();
    for instruction in program {
        match instruction {
            Instruction::Push(value) => stack.push(*value),
            Instruction::Add => {
                let b = stack.pop()?;
                let a = stack.pop()?;
                stack.push(a + b);
            }
            Instruction::Multiply => {
                let b = stack.pop()?;
                let a = stack.pop()?;
                stack.push(a * b);
            }
        }
    }
    stack.pop()
}

fn main() {
    let program = vec![Instruction::Push(2), Instruction::Push(3), Instruction::Add];
    match run(&program) {
        Some(result) => println!("Result: {}", result),
        None => println!("The stack was empty"),
    }
}
