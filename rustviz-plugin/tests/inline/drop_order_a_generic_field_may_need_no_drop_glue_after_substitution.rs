fn target<T>(x: &mut (T, usize)) -> &mut (T, usize) { x }
fn f<T: Default>(c: &mut (T, usize)) {
    target(c).0 = T::default();
}
