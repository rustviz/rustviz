fn run<'a>(f: impl FnOnce() -> &'a mut i32) -> &'a mut i32 {
    f()
}

fn keep<'a>(f: impl FnOnce() -> &'a mut i32) -> Option<&'a mut i32> {
    Some(f())
}

fn keep_shared<'a>(f: impl FnOnce() -> &'a i32) -> Option<&'a i32> {
    Some(f())
}

pub fn direct() {
    let mut value = 0;
    let result = run(|| &mut value);
    *result += 1;
    assert_eq!(value, 1);
}

pub fn from_binding() {
    let mut value = 0;
    let reference = &value;
    let closure = move || reference;
    let result = keep_shared(&closure);
    assert_eq!(*result.unwrap(), 0);
    value += 1;
    assert_eq!(value, 1);
}

struct Callback<F> {
    closure: F,
}

pub fn from_field() {
    let mut value = 0;
    let reference = &value;
    let callback = Callback { closure: move || reference };
    let result = keep_shared(&callback.closure);
    assert_eq!(*result.unwrap(), 0);
    value += 1;
    assert_eq!(value, 1);
}

pub struct Pair {
    first: i32,
    second: i32,
}

pub fn captured_field(mut pair: Pair) {
    let result = keep(|| &mut pair.first);
    pair.second += 1;
    *result.unwrap() += 1;
    assert_eq!(pair.first, 1);
}

pub fn captured_through_reference(pair: &mut Pair) {
    let result = keep(|| &mut (*pair).first);
    pair.second += 1;
    *result.unwrap() += 1;
    assert_eq!(pair.first, 1);
}

fn choose<'a>(flag: bool, left: impl FnOnce() -> &'a mut i32, right: impl FnOnce() -> &'a mut i32) -> &'a mut i32 {
    if flag { left() } else { right() }
}

pub fn ambiguous(flag: bool) {
    let mut left = 0;
    let mut right = 0;
    let selected = choose(flag, || &mut left, || &mut right);
    *selected += 1;
    assert_eq!(left + right, 1);
}

pub fn captured_shared_projection(pair: &mut Pair) {
    let result = keep_shared(|| &(*pair).first);
    pair.second += 1;
    std::hint::black_box(*result.unwrap());
    pair.first += 1;
}

fn run_shared<'a>(g: impl FnOnce() -> &'a i32) -> &'a i32 {
    g()
}

pub fn explicit_callable_args() {
    let x = 1;
    let cb = || &x;
    let apply = |g| run_shared(g);
    let result = apply(cb);
    std::hint::black_box(result);
    let by_ref = |g: &_| run_shared(g);
    let ref_result = by_ref(&cb);
    std::hint::black_box(ref_result);
}

pub fn captured_variant(option: &mut Option<i32>) {
    let Some(ref value) = *option else { return };
    let callback = move || value;
    let result = keep_shared(&callback);
    std::hint::black_box(result);
    std::hint::black_box(&mut *option);
}

fn both<'a>(
    f: impl FnOnce() -> &'a i32, g: impl FnOnce() -> &'a i32,
) -> Option<(&'a i32, &'a i32)> {
    Some((f(), g()))
}

pub fn two_callbacks() {
    let left = 1;
    let right = 2;
    let f = || &left;
    let g = || &right;
    let result = both(&f, &g);
    std::hint::black_box(result);
}

fn only_arg<'a>(_: impl FnOnce() -> &'a i32, actual: &'a i32) -> &'a i32 {
    actual
}

pub fn ignores_callback() {
    let x = 1;
    let y = 2;
    let ignored = only_arg(|| &x, &y);
    assert_eq!(*ignored, y);
}

fn pack<'a, 'b>(f: impl FnOnce() -> &'a i32, b: &'b i32) -> (&'a i32, &'b i32) {
    (f(), b)
}

pub fn field_signature(flag: bool) {
    let x = 1;
    let y = 2;
    let choice = if flag { &x } else { &y };
    let callback = move || choice;
    let first;
    {
        let short = 3;
        let result = pack(&callback, &short);
        first = result.0;
    }
    std::hint::black_box(first);
}
