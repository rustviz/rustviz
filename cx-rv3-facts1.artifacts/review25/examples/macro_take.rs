macro_rules! take { ($s:ident) => { std::mem::drop($s) } }
fn take_it(s:String) {
    take!(s);
}
