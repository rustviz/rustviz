fn main() {
    let mut left = vec![1, 2, 3];
    let mut right = vec![4, 5];
    let longer = if left.len() > right.len() {
        &mut left
    } else {
        &mut right
    };
    longer.push(9);
    println!("{left:?} {right:?}");
}
