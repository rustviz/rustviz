fn assigned_later(mut o: Option<String>) {
    let Some(ref s) = o else {
        o = Some(String::from("new"));
        return;
    };
    let n = s.len();
}
fn indirect(mut o: Option<String>) {
    fn change(v: &mut Option<String>) { *v = Some(String::from("changed")); }
    if let None = o {
        change(&mut o);
        return;
    }
}
