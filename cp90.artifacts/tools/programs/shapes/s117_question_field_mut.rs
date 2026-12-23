struct Stack {
    values: Vec<i32>,
    adds: u32,
}

fn add_top(stack: &mut Stack) -> Option<i32> {
    let values = &mut stack.values;
    let first = values.pop()?;
    let second = values.pop()?;
    values.push(first + second);
    stack.adds += 1;
    Some(first + second)
}
