use std::cell::Ref;
use std::rc::Rc;
fn names(pair:&Ref<'_,Rc<(String,String)>>)->usize {
    pair.0.len()+pair.1.len()
}
fn captured(check:&Box<dyn Fn(&str) -> bool>) -> bool { check("ok") }
fn tuples(x:&(u8, u8, u8, u8, u8, String)) -> usize { x.5.len() }
fn reborrow<'a>(xs:&'a [String]) -> &'a String {
    let slice=&xs[..];
    &slice[0]
}
