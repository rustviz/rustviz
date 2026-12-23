macro_rules! check { ($x:expr) => { !$x? }; }
fn test(a:Option<String>,b:Option<bool>)->Option<usize>{
    if let Some(s)=a && check!(b) {
        drop(s);
        Some(1)
    }else{None}
}
