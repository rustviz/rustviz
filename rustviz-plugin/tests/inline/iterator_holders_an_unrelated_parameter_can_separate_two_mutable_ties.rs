fn first<'a>(x: &'a mut i32, _y: &'a mut i32) -> &'a i32 { x }
fn run(mut left: i32, mut right: i32) {
    let answer = first(&mut left, &mut right);
    println!("{}", answer);
    right += 1;
}
