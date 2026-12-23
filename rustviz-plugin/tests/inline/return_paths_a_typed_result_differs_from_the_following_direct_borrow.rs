fn pick<'a>(x: &'a mut String, y: &'a mut String) -> &'a mut String {
    y
}
fn f(mut first: String, mut second: String) {
    let answer: &mut String = pick(&mut second, &mut first);
    answer.clear();
    let direct = &mut second;
    direct.clear();
}
