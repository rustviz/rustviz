fn first<'a>(x: &'a String, _flag: bool, _y: &'a String) -> &'a String { x }
fn run(left: String, mut right: String) {
    let answer = first(&left, false, &right);
    println!("{}", answer);
    right.push('!');
}
