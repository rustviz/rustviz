pub struct D<'a>(Vec<&'a String>); impl Drop for D<'_> { fn drop(&mut self) {} } pub fn f() { let mut v = D(Vec::new()); let s = String::new(); v.0.push(&s); }
