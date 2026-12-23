fn twice<'a, F, G>(first: F, second: G) -> &'a mut i32
where F: FnOnce() -> &'a mut i32, G: FnOnce() -> &'a mut i32 {
    first();
    second()
}
fn other<'a>(discard: impl FnOnce() -> &'a mut i32, value: &'a mut i32) -> &'a mut i32 {
    let _ = discard();
    value
}
fn frozen<'a>(provide: impl FnOnce() -> &'a mut i32) -> &'a i32 {
    provide()
}
fn indirect<'a>(take: impl FnOnce() -> &'a mut i32) -> &'a mut i32 {
    let result = take();
    result
}
fn branches<'a, F>(test: bool, next: F, alt: &'a mut i32) -> &'a mut i32
where F: FnOnce() -> &'a mut i32 {
    if test { next() } else { alt }
}
