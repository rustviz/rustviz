use std::ops::{Neg,Not};
#[derive(Clone,Copy)]
struct Number(i32);
impl Neg for Number {
    type Output=Self;
    fn neg(self)->Self { Number(-self.0) }
}
impl Not for Number {
    type Output=Self;
    fn not(self)->Self { Number(!self.0) }
}
fn main(){
    let s=String::from("s");
    let d=&( /* * ! */ (* /* * */ s));
    let n=Number(1);
    let m=( /* - ! */(- /* - */ n));
    let z=( /* ! */ !(-m));
    std::hint::black_box((d,z));
}
