fn pair(x: &mut (String, u32)) -> &mut (String, u32) { x }
fn number() -> u32 { 7 }
fn f(c: &mut (String, u32)) {
    pair(c).1 = number();
}
