struct H<'a>(&'a String);
impl Drop for H<'_> { fn drop(&mut self) {} }
fn f(mut s:String) {
    let a=&H(&s);
    {
        let b=&H(&s);
        let n=0;
    }
    let m=1;
}
