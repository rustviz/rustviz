use std::mem::{replace, ManuallyDrop};
struct Data(u32);
fn f(numbers: &mut Vec<u32>, ms: &mut Vec<ManuallyDrop<String>>,
     data: &mut Vec<Data>, v: &mut Vec<String>, s: String) -> String {
    numbers[0] = 7;
    ms[0] = ManuallyDrop::new(String::new());
    data[0] = Data(2);
    replace(&mut v[0], s)
}
fn local() -> String {
    let v: String;
    v = String::new();
    v
}
