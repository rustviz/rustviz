fn swap(mut s:String,mut t:String,x:String) {
    if x.len() > 1 {
        drop(x);
    } else if s.len() > 1 {
        (s,t)=(t,s);
    }
}
