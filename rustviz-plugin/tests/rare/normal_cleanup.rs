pub fn from_binding(a:String,c:bool) {
    let t;
    if let _=a && { t=a; c } {}
    let n=1;
}
pub fn real(a:String,c:bool) {
    let t;
    if c && { t=a; c } {}
    let n=1;
}
pub fn either(a:String,c:bool) {
    let t;
    if let (..)=() && { t=a; c } {}
    let n=1;
}
pub fn field(mut x:(String,String),c:bool) {
    let t;
    if let _=x.0 && { t=x.0; c } {}
    let n=1;
}
pub fn replaced(a:String, b:String,c:bool) {
    let mut t;
    if let _=a && { t=a; c } {}
    t=b;
    let n=1;
}
pub fn replaced_real(a:String,b:String,c:bool) {
    let mut t;
    if c && { t=a; c } {}
    t=b;
    let n=1;
}
pub fn if_only(c:bool) {
    let t;
    if let true=c {
        t=String::new();
    }
    let n=1;
}
pub fn always(c:bool) {
    let t;
    if let _=c {
        t=String::new();
    }
    let n=1;
}
