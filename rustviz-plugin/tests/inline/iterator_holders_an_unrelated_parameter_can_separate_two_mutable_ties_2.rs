fn first<'a>(x: &'a mut i32, _flag: bool, _y: &'a mut i32) -> &'a mut i32 { x }
fn run(mut left: i32, mut right: i32) {
    let answer = first(&mut left, false, &mut right);
    *answer += 1;
    right += 1;
}
