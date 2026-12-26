fn view(_: &mut String) -> impl Copy + 'static { 0 }
fn result(mut a: String) {
    let n = view(&mut a);
    drop(a);
    drop(n);
}
fn packed(s: String) {
    let c = Some(&s);
    drop(c);
    let n = s.len();
    drop(s);
    let size = n + 1;
}
async fn pause(text: String) -> usize {
    let r = &text;
    async {}.await;
    r.len()
}
