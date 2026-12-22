fn sum_until(stack: &mut Vec<Option<i32>>) -> Option<i32> {
    let mut total = 0;
    while let Some(top) = stack.pop() {
        let number = top?;
        total += number;
        if total > 10 {
            return Some(total);
        }
    }
    Some(total)
}

fn main() {
    let mut stack = vec![Some(1), None, Some(4), Some(2)];
    let result = sum_until(&mut stack);
    println!("{result:?}");
    println!("{}", stack.len());
}
