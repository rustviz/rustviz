fn none<'a>(_x: &'a String, _y: &'a String) -> Option<&'a String> { None }
fn run(left: String, mut right: String) {
    let answer = none(&left, &right);
    println!("{:?}", answer);
    right.push('!');
}
