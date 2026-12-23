pub struct Slot(pub Option<u8>);
impl Slot {
    pub fn get(&self) -> Option<&u8> {
        let x = self.0.as_ref()?;
        Some(x)
    }
}
