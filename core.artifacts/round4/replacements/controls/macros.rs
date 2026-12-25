macro_rules! assign {
    ($place:expr, $new:expr) => { $place = $new }
}
macro_rules! head {
    ($vec:expr, $new:expr) => { $vec[0] = $new }
}
fn f(mut v: Vec<String>, x: String, y: String) {
    assign!(v[1], x);
    head!(v, y);
}
