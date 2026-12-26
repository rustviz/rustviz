use std::collections::{HashMap,VecDeque};
struct Store { code:HashMap<u32,String>, words:VecDeque<String>, counts:HashMap<u32,i32> }
fn fields(store:&mut Store) {
    let _a=&store.code[&0];
    let _b=&store.words[0];
    let _c=store.counts[&1];
}
fn map(text:HashMap<String,String>,v:VecDeque<String>) {
    let a=&text["hi"];
    let b=&v[1];
    let _=(a,b);
}
fn mutable(q:&mut VecDeque<String>,x:String) {
    q[0]=x;
}
fn key(v:HashMap<&str,String>) {
    let _n=&v["hello"];
}
fn ranges(v:Vec<u8>,s:String,x:&mut [i32]) {
    let _r=&v[1..];
    let _s=&s[..];
    let _f=&mut x[..];
}
fn parts(a: [String;2]) {
    let _x=&a[0];
    let [left,right]=a;
    drop(left);
    drop(right);
}
