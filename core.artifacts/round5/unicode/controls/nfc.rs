fn f(á:String) {
    let r=&á;
    let _n=r.len();
    let x=á;
    drop(x);
}
fn raw(r#Å:String) {
    let ç=r#Å;
    let ḉ=ç;
    drop(ḉ);
}
fn shadow(갗:String) {
    let x=갗;
    let 갗=x;
    let f=||갗.len();
    let _=f();
    drop(갗);
}
fn either(x:Result<String,String>) {
    match x {
        Ok(á) | Err(á) if !á.is_empty() => drop(á),
        _=>(),
    }
}
fn adjacent(á:String,à:String) {
    let ä=&á;
    let è=&à;
    drop(ä);
    drop(è);
    drop((á,à));
}
