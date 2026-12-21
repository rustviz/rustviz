// TR1: assertions are runtime witnesses, independent of rendered text.
struct Nested { pair: (String, (String, u32)) }
fn make(s: &str) -> String { s.to_owned() }
fn swap() {
    let mut left = make("left");
    let mut right = make("right");
    let l = left.as_ptr();
    let r = right.as_ptr();
    (left, right) = (right, left);
    assert_eq!(left.as_ptr(), r);
    assert_eq!(right.as_ptr(), l);
}
fn nested() {
    let a = make("a");
    let b = make("b");
    let p = b.as_ptr();
    let value = Nested { pair: (a, (b, 7)) };
    assert_eq!(value.pair.1.0.as_ptr(), p);
    assert_eq!(value.pair.0, "a");
}
fn write_slot() {
    let mut text = make("before");
    let slot = &mut text;
    *slot = make("after");
    assert_eq!(text, "after");
}
fn loop_parts() {
    let values = vec![(make("first"), make("second"))];
    for (first, second) in values {
        assert_eq!(first, "first");
        assert_eq!(second, "second");
    }
}
static WORDS: [&str; 2] = ["static", "other"];
fn static_ref() -> &'static str { WORDS[0] }
fn indirect(f: fn() -> &'static str) -> &'static str {
    f()
}
fn indirect_receipt(f: fn() -> &'static str) {
    let result = f();
    assert!(std::ptr::eq(result, WORDS[0]));
}
fn macro_elements() {
    let element = make("element");
    let p = element.as_ptr();
    let values = vec![element, make("call")];
    assert_eq!(values[0].as_ptr(), p);
    assert_eq!(values[1], "call");
}
fn multiline() -> i32 {
    let a = 2;
    let b = 3;
    <i32 as std::ops::Add>::add(
        a,
        b,
    )
}
fn formatted() -> String { format!("{}", make("formatted")) }
fn fallible() -> Result<String, ()> { Ok(make("ok")) }
fn checked() -> Result<String, ()> {
    let checked = fallible()?;
    Ok(checked)
}
fn wide() -> u16 { 259 }
fn narrowed() -> u8 { wide() as u8 }
fn main() {
    swap(); nested(); write_slot(); loop_parts(); macro_elements();
    indirect_receipt(static_ref);
    assert!(std::ptr::eq(indirect(static_ref), WORDS[0]));
    assert_eq!(multiline(), 5);
    assert_eq!(formatted(), "formatted");
    assert_eq!(checked(), Ok(String::from("ok")));
    assert_eq!(narrowed(), 3);
}
