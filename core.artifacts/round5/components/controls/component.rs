fn local(s: String) {
    let p = (s.len(), s);
    drop(p);
}
fn returned(s: String) -> (usize,String) {
    (s.len(),s)
}
fn variant(s: &str) -> Option<usize> {
    Some(s.len())
}
fn reference(s: &str) -> Option<&str> {
    Some(s.trim())
}
fn nested(s: String) -> Option<(usize,String)> {
    Some((s.len(),s))
}
fn passed(s:String) {
    drop([s.len(),s.capacity()]);
}
fn direct(s: String) -> usize { s.len() }
fn named(s: &str) {
    let n=s.len();
    drop(n);
}
fn again(s:&str) -> (usize,usize) { (s.len(), s.len()) }
fn several(c:bool,s:&str) -> Option<usize> {
    if c { Some(s.len()) } else { None }
}
struct C { n:usize }
fn field(s:String) {
    let c=C { n:s.len() };
    drop(c);
}
fn make<'a>(s:&'a str) -> (String,&'a str) {
    (s.to_owned(),s.trim())
}
fn branch(c:bool,s:&str) {
    let pair = if c { (s.len(),s) } else { (0,s) };
    drop(pair);
}
fn op(s:String) -> (bool,usize) {
    (s=="a",s.len())
}
fn as_ref(s:&String) -> (&String,usize) { (s,s.len()) }
