fn choose<'a>(left: &'a mut String, right: &'a mut String, flag: bool) -> &'a mut String {
    let select = move || if flag { left } else { right };
    select()
}
fn caller(mut a: String, mut b: String, test: bool) {
    let answer = choose(&mut a, &mut b, test);
    answer.clear();
}
