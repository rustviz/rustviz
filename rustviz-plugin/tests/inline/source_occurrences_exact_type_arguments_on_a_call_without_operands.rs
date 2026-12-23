fn require<T>() {}
fn f(s: String) {
    require::<Box<&'static [u8]>>();
    require::<std::sync::Arc<u8>>();
    drop(s);
}
