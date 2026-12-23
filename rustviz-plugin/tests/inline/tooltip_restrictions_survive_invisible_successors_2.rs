struct Guard<'a>(&'a mut String);
impl Drop for Guard<'_> { fn drop(&mut self) {self.0.push('!');} }
fn main(){
    let mut s=String::from("hi");
    let _g=Guard(&mut s);
    loop {
        // probe
    }
}
