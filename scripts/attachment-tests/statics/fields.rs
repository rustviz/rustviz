struct Data { value: u32, name: &'static str }
static mut CURRENT: Data = Data { value: 1, name: "a" };
static TEXT: Data = Data { value: 2, name: "b" };
fn main() {
    unsafe { CURRENT.value = 5; }
    let len = TEXT.name.len();
    println!("{len}");
}
