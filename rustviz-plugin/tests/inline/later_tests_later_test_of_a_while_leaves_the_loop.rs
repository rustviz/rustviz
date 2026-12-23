fn pop_while_short(stack: &mut Vec<String>, limit: usize) -> usize {
    let mut popped = 0;
    while let Some(top) = stack.last() && top.len() <= limit {
        let _ = stack.pop();
        popped += 1;
    }
    popped
}
