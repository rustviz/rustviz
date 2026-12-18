fn split(mut arr: [i32; 2]) {
    let (x, y) = arr.split_at_mut(1);
    println!("{}", x[0]);
    println!("{}", y[0]);
}
