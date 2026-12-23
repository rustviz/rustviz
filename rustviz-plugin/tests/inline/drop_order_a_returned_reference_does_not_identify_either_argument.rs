fn choose<'a>(one: &'a mut (String, String), two: &'a mut (String, String), c: bool) -> &'a mut (String, String) { if c { one } else { two } }
fn f(c: &mut (String, String), next: String, d: &mut (String, String), yes: bool) {
    choose(c, d, yes).1 = next;
}
