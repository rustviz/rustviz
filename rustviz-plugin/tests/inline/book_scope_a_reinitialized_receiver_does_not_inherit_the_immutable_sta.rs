struct Package { inner: String }
impl Package {
    fn take(self) -> String {
        self.inner
    }
    fn replace(mut self) -> String {
        let old = self.inner;
        self.inner = String::from("new");
        old
    }
}
fn main() {
    let item = Package { inner: String::new() };
    let other = Package { inner: item.take() };
    println!("{}", other.replace());
}
