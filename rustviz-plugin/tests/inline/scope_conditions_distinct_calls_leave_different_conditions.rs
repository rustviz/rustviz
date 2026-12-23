macro_rules! check { ($x:expr) => { $x? }; }
fn test(a:Option<String>,b:Option<bool>,c:Option<bool>)->Option<usize>{
    if let Some(s)=a && check!(b) && check!(c) {
        Some(s.len())
    }else{None}
}
