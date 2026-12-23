struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn replace_both(mut a: Guard, mut b: Guard, oa: Option<Guard>, ob: Option<Guard>) -> Option<(Guard, Guard)> {
    (a, b) = (oa?, ob?);
    Some((a, b))
}
