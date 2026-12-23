fn slot(x: &mut (String, String)) -> &mut (String, String) { x }
fn f(make: fn() -> String, mut a: (String, String)) {
    slot(&mut a).1 = make();
}
