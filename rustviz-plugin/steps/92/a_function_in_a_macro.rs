macro_rules! library {
    ($result:ty, $name:ident() $body:block) => {
        #[cfg(any())]
        fn $name() -> $result $body
        fn read() { let n = $name(); }
    };
}
library!(String, title() { String::from("Maps") });
fn title() -> i32 { 42 } // rustviz: hide

fn main() {
    let x = title();
    let y = x;
    let again = &x;
}
