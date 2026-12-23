fn whichever<'a>(one: &'a mut (String, String), two: &'a mut (String, String), c: bool)
    -> &'a mut (String, String) { if c { one } else { two } }
fn swap(one: &mut (String, String), two: &mut (String, String), c: bool) {
    whichever(one, two, c).0 = String::new();
}
