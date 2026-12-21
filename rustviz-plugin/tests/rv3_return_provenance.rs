use std::ops::Deref;
static GLOBAL: i32 = 99;
fn unrelated<'a>(_: &'a i32) -> &'a i32 { &GLOBAL }
fn outer(x: &i32) -> &i32 { unrelated(x) }
fn identity(x: &i32) -> &i32 { x }
fn identity_outer(x: &i32) -> &i32 { identity(x) }
fn indirect(f: for<'a> fn(&'a i32) -> &'a i32, x: &i32) -> &i32 { f(x) }
struct Redirect(i32);
impl Deref for Redirect {
    type Target = i32;
    fn deref(&self) -> &i32 { &GLOBAL }
}
fn custom(x: &Redirect) -> &i32 { x }
fn main() {
    let input = 7;
    let result = outer(&input);
    let same = identity_outer(&input);
    let unknown = indirect(unrelated, &input);
    let redirected = Redirect(8);
    let custom_result = custom(&redirected);
    println!("points_to_input={} identity={} indirect={} custom={}",
        std::ptr::eq(result, &input), std::ptr::eq(same, &input),
        std::ptr::eq(unknown, &GLOBAL), std::ptr::eq(custom_result, &GLOBAL));
}
