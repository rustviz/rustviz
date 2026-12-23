struct Counter(u32);
static GLOBAL:Counter=Counter(9);
fn f(){
    let r:&'static Counter=&GLOBAL;
    let _=r.0;
}
