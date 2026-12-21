struct Replace<'a>(&'a mut Option<String>);
impl Drop for Replace<'_> {
    fn drop(&mut self) {
        *self.0 = None;
    }
}
fn main() {
    let mut slot = Some(String::from("x"));
    {
        let _change = Replace(&mut slot);
    }
    assert!(slot.is_none());
}
