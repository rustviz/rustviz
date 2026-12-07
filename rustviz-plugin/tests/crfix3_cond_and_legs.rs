// CR23: `s.value == "a"` runs only when `y.len() < 10` is true (`&&`
// short-circuits), so s.value's comparison borrow happens on that leg only.
struct S { value: String, from: String }
fn main() {
    let z = String::from("zero"); let y = &z;
    let s = S { value: String::from("a"), from: String::from("b") };
    if y.len() < 10 && s.value == "a" { let v = s.value; let _ = v.len(); }
    let _ = s.from;
}
