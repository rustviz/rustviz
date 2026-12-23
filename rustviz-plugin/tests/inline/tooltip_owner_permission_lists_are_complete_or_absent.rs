fn f(x:String,c:bool){
    let a=String::new();
    if c {drop(x);}
    drop(a)
}
