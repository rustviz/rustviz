fn mutable(v: &mut Vec<String>, i: usize) -> &mut String {
    &mut v[i]
}
fn read_only(v: &mut Vec<String>, i: usize) -> &String {
    &v[i]
}
fn coerced(v: &mut Vec<String>, i: usize) -> &String {
    &mut v[i]
}
fn indirect(v: &mut Vec<String>, i: usize) -> &String {
    &*(&mut v[i])
}
fn mutable_slice(v: &mut Vec<i32>) -> &mut [i32] {
    &mut v[..]
}
fn coerced_slice(v: &mut Vec<i32>) -> &[i32] {
    &mut v[..]
}
fn only_shared(v: &Vec<String>, i: usize) -> &String {
    &v[i]
}
