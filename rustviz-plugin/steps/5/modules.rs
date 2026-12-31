#[path="."]
pub mod a {
    pub type T = i32;
    pub fn through(t:T) -> T { t }
    #[path="shared.rs"] pub mod m;
}
#[path="."]
pub mod b {
    pub type T = String;
    pub fn through(t:T) -> T { t }
    #[path="shared.rs"] pub mod m;
}
