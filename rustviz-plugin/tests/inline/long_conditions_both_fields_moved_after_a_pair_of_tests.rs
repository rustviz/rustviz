struct Pair { a:String, b:String }
pub fn f(s3: String,s4: String) {
    let p = Pair{a:String::new(),b:String::new()};
    let s = p.b;
    if s3.len() > 1 {
        drop(s3);
    } else if s4.len() > 1 {
        let arr = [p.a, s3.clone()];
        drop(arr);
    }
    drop(s);
}
