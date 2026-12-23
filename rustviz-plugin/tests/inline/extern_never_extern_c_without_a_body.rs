unsafe extern "C" {
    fn _exit(code: i32) -> !;
}
pub fn example(flag: bool) {
    let word = String::from("stored");
    if flag {
        unsafe { _exit(1) }
    }
    println!("{word}");
}
