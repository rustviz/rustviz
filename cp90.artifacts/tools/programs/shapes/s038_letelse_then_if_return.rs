fn pop_even(stack: &mut Vec<i32>) -> Option<i32> {
    let Some(top) = stack.pop() else {
        return None;
    };
    if top % 2 != 0 {
        stack.push(top);
        return None;
    }
    Some(top)
}
