fn first(b:bool,mut s:String) {
    let r=&mut s;
    assert!(b,"{s}");
    r.clear();
}
fn direct(s:String) { println!("{s}"); panic!("{s}"); }
fn sometimes(s:String,b:bool) { assert!(b, "{}", &s); }
fn condition(s:String) { assert!(s.is_empty()); }
fn condition_and_message(s:String) { assert!(s.is_empty(),"{s}"); }
fn each(s:String,t:String) { assert_eq!(s,t); }
fn condition_and_move(b:bool,mut s:String) {
    let r=&mut s;
    assert!(b,"{:?}",drop(s));
    r.clear();
}
fn debug(s:String,b:bool) { debug_assert!(b,"{s}"); }
fn nested(s:String) { panic!("{}",s.len()); }
fn argument(s:String) { println!("{}",s.len()); }
macro_rules! show { ($e:expr) => { panic!("{}",$e) } }
fn local(s:String) { show!(s); }
