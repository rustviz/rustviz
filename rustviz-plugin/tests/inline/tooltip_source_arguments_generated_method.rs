use std::collections::BTreeMap;
macro_rules! add {
    ($m:expr, $x:expr) => { $m.insert($x, String::from("a")) }
}
macro_rules! put {
    ($m:expr, $key:expr,$val:expr) => { $m.insert($key,$val) }
}
fn main(){
    let mut m=BTreeMap::new();
    let key=String::from("x");
    add!(m,key);
    let v=String::from("y");
    put!(m,String::from("z"),v);
    let mut w=vec![];
    let x=String::from("a");
    put!(w,0,x);
    println!("{w:?} {m:?}");
}
