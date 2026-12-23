fn spinning() -> ! { loop {} }
fn done() -> ! { std::process::exit(0) }
fn stop() -> ! { panic!("stop") }
fn example(a:bool,b:bool,c:bool){
    let s = String::from("abc");
    if a {
        spinning();
    }
    if b {
        done();
    }
    if c {
        stop();
    }
    drop(s);
}
