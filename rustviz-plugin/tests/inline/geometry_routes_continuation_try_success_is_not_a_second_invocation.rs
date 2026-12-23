fn staged_borrow(arg: Option<u32>) -> Option<()> {
    let mut sum = 0;
    let mut f = |n| { sum += n; };
    f(arg?);
    Some(())
}
fn last_char(text: &str) -> Option<char> {
    text.lines().next()?.chars().last()
}
