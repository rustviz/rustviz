fn forever(_: &String) -> ! { loop {} }
fn stop(_: &String) -> ! { panic!() }
fn unit(_: &String) { panic!() }
fn pass(_: &String) {}
fn exit(_: &mut String) -> ! { loop {} }
fn pass_mut(_: &mut String) {}
fn never(s:String,t:String,b:bool) {
    if b { stop(&s); }
    drop(t);
}
fn stays(s:String,t:String,b:bool) {
    if b { unit(&s); }
    drop(t);
}
fn loops(s:String,t:String,b:bool) {
    if b { forever(&s); }
    drop(t);
}
fn ordinary(s:String,t:String,b:bool) {
    if b { pass(&s); }
    drop(t);
}
fn closure(s:String) { let f=|_:&String| -> ! {loop {}}; f(&s); }
fn pointer(f:fn(&String)->!,s:String) { f(&s); }
fn pair(s:String,b:bool) { pass(&s); if b {stop(&s);} }
fn write(mut s:String) { pass_mut(&mut s); exit(&mut s); }
fn through(r:&mut String,b:bool) {
    pass_mut(r);
    if b {exit(r);}
    r.clear();
}
fn indirect(f:fn(&String)->!,s:String,t:String,b:bool) {
    if b { f(&s); }
    drop(t);
}
