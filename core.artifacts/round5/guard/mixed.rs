fn several(x:Option<String>,b:bool) -> String {
    match x {
        Some(v) if {
            let f=|| v.len();
            if b {
                return String::new()
            }
            f()>1
        } => v,
        Some(v) if v.len()>2 => v,
        _=>String::new(),
    }
}
fn mixed(mut x:Option<(String,String)>, c:bool){
    match x {
        Some((a, ref mut b)) if {
            let ok=a.len()>b.len();
            if ok {
                let _=c;
                c
            } else {
                !c
            }
        } => b.push_str(&a),
        _=>(),
    }
}
fn competing(mut x:Option<(String,String)>, c:bool){
    match x {
        Some((a, ref mut b))|Some((ref mut b, a)) if {
            let ok=a.len()>b.len();
            ok && c
        } => b.push_str(&a),
        _=>(),
    }
}
