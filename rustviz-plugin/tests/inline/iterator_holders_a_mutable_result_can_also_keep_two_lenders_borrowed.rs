fn choose<'a>(x: &'a mut i32, _y: &'a mut i32) -> &'a mut i32 { x }
fn f(mut left: i32, mut right: i32) {
    let answer = choose(&mut left, &mut right);
    *answer += 1;
    drop(answer);
    right += 1;
}
