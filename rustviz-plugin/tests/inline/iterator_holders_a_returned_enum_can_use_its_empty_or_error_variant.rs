fn failure<'a>(_x: &'a String) -> Result<&'a String, i32> { Err(1) }
fn run(mut right: String) {
    let answer = failure(&right);
    println!("{:?}", answer);
    right.push('!');
}
