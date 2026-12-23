mod other {
    pub struct String;
    impl String {
        pub fn from(_: &str) -> Self { Self }
    }
}
fn main() {
    let s = other::String::from("a");
    let standard = std::string::String::from("b");
    let _ = (s, standard);
}
