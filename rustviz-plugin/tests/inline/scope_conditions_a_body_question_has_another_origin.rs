macro_rules! check { ($x:expr) => { !$x? }; }
fn test(a:Option<String>,b:Option<bool>,c:Option<usize>)->Option<usize>{
    if let Some(s)=a && check!(b) {
        Some(c?+s.len())
    }else{None}
}
