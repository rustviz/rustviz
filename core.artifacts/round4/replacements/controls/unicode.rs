fn row(mut données: Vec<String>, i: usize, a: String, b: String) {
    données[
        /* old cell */ i
    ] = a;
    données[if i < 1 { 0 } else { 1 }] = b;
}
fn slot<'a>(a: &'a mut (String, i32), _: &str) -> &'a mut (String, i32) { a }
fn selected(a: &mut (String, i32), s: String) {
    slot(a, "/*literal*/ & < >").0 = s;
}
fn raw(mut r#type: Vec<String>, s: String) {
    r#type[0] = s;
}
