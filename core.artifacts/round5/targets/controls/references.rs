fn shared(s:&String,n:&u32,t:&&String) {
    let (a,b,c)=(s,*n,*t);
    let _=a.len()+c.len()+b as usize;
}
fn unique(s:&mut String,n:&mut u32,t:&&mut u32) {
    s.push('!');
    *n+=**t;
}
fn param<T: Copy,U>(s:&T,t:&U,v:&mut U) {
    let _s=*s;
    let (_t,_v)=(t,v);
}
fn unsized_targets(a:&str,b:&[i32],c:&[String]) {
    let _=(a.len(),b.len(),c.len());
}
struct H<'a> { a: &'a String, b:&'a mut String, c:&'a i32 }
fn fields(h:H<'_>){
    let _n=h.a.len();
    h.b.clear();
    let _k=*h.c;
}
fn closure(s:&String) {
    let f=move || s.len();
    let _=f();
}
fn static_ref(s: &'static String) {
    let b=s;
    let a=b;
}
