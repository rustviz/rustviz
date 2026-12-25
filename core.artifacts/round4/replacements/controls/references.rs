fn access(v: &mut Vec<&mut String>, p: String, q: String) {
    *v[0] = p;
    *(&mut *v[1]) = q;
}
fn boxed(v: &mut Vec<Box<String>>, a: String, b: String) {
    *v[0] = a;
    v[0] = Box::new(b);
}
fn wrap(v: &mut Vec<String>, a: String, b: String) {
    (*(&mut v[0])) = a;
    (*v)[1] = b;
}
fn indirect(v: &mut Vec<String>, i: usize, a: String, b: String) {
    *v.get_mut(i).unwrap() = a;
    *v.get_mut(i).unwrap() = b;
}
