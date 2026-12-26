struct K(u8);
struct Holder<'a>(&'a mut String);
impl Drop for Holder<'_> {
    fn drop(&mut self){ self.0.push('!'); }
}
fn anonymous(s:&mut String) {
    let pair=(K(2),Holder(s));
    drop(pair.0);
}
fn observed(s:&mut String) {
    let pair=(K(2),Holder(s));
    drop(pair.0);
    drop(&pair.1);
}
fn conditional(s:&mut String,c:bool) {
    let pair=(K(0),K(2),Holder(s));
    if c {drop(pair.0)} else {drop(pair.1)}
}
fn both(s:&mut String,t:&mut String,c:bool) {
    let pair=(K(2),Holder(s),Holder(t));
    if c {drop(pair.0)}
}
fn overwrite(s:&mut String,t:&mut String) {
    let mut pair=(K(0),Holder(s));
    drop(pair.0);
    pair=(K(1),Holder(t));
    s.clear();
}
fn refs(a:&mut i8,b:&mut i8,x:String,c:bool){
    let pair=(a,b,x);
    if c {drop(pair.0)} else {drop(pair.1)}
}
