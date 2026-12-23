fn f(flag:bool){
    let s=String::new();
    let r=&s;
    if flag { println!("{r}"); } else { drop(s); }
}
