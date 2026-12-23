fn slot(x: &mut (String, (String, String))) -> &mut (String, (String, String)) { x }
fn f(make: fn() -> String, mut a: (String, (String, String))) {
    slot(&mut a).1.0 = make();
}
