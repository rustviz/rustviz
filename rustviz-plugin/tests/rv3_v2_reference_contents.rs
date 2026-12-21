// V2: complete typed reaching values, independent of lifetime ties.
// Runtime pointer witnesses and E0502/E0499 probes are retained with the report.
fn identity(x: &i32) -> &i32 { x }
fn component<'a>(pair: (&'a i32, &'a i32)) -> &'a i32 { pair.1 }
fn wrapped(x: &i32) -> Option<&i32> { Some(x) }
static GLOBAL: i32 = 97;
fn opaque<'a>(_: &'a i32) -> &'a i32 { &GLOBAL }
struct Pair<'a> { left: &'a i32, right: &'a i32 }

fn main() {
    let a = 11;
    let b = 23;
    let direct = identity(&a);
    assert!(std::ptr::eq(direct, &a));
    let selected = component((&a, &b));
    assert!(std::ptr::eq(selected, &b));
    let result = wrapped(&a);
    if let Some(payload) = result {
        assert!(std::ptr::eq(payload, &a));
    }
    let hidden = opaque(&a);
    assert!(std::ptr::eq(hidden, &GLOBAL));
    let flag = std::env::args().len() > 1;
    let incomplete = if flag { &a } else { opaque(&b) };
    assert!(!std::ptr::eq(incomplete, &b));
    let mut pair = Pair { left: &a, right: &b };
    let copied = pair.left;
    pair.left = pair.right;
    let repointed = pair.left;
    assert!(std::ptr::eq(copied, &a));
    assert!(std::ptr::eq(repointed, &b));
    let values = vec![31, 43];
    if let Some(first) = values.first() {
        assert!(std::ptr::eq(first, &values[0]));
    }
    let view = values.as_slice();
    assert!(std::ptr::eq(view.as_ptr(), values.as_ptr()));
    let closure = || &b;
    let captured = closure();
    assert!(std::ptr::eq(captured, &b));
    println!("identity, component, payload, static, alternatives, copied fields, views, capture: ok");
    local_argument(13);
}

fn local_argument(x: i32) {
    let here = &x;
    assert!(std::ptr::eq(here, &x));
}
