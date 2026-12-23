fn main() {
    let mut left = vec![1, 2];
    let mut right = vec![10];

    let mut target = &mut left;
    target.push(3);

    target = &mut right;
    target.push(20);
    target.push(30);

    left.push(4);
    println!("Left: {:?}", left);
    println!("Right: {:?}", right);
}
