// Different operands leave different evidence on the same column.
fn test_payload(r: Result<Option<usize>, Option<usize>>) -> bool {
    match r {
        Ok(Some(_)) | Err(None) => true,
        Err(Some(_)) | Ok(None) => false,
    }
}
fn choose(c: bool, s: String) {
    if c { drop(s); } else { let _ = s.len(); }
}
fn separate(c: bool, s: String) {
    if c {
        drop(s);
    } else {
        let _ = s.len();
    }
}
fn indexing(mut v: Vec<usize>, c: bool) {
    v.push(v[0] + v[1]);
    v.push(if c { v[0] } else { v[1] });
}
fn main() {}
fn third_way(c:u8,s:String) {
    if c==1 { drop(s); return; } else if c==2 { return; } else { let _=s.len(); }
    drop(s);
}
fn all_leave(c:u8,s:String) {
    if c==1 { drop(s); return; } else if c==2 { return; } else { return; }
}
