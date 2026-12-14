use std::future::Future;
use std::task::{Context, Waker};

fn async_direct_capture(c: bool, o: Option<i32>, s: &mut String) {
    let show = async || {
        println!("{}", s);
    };
    let fut = show();
    let r = &*s;
    let Some(x) = o else {
        let _ = &*s;
        drop(fut);
        s.push('!');
        return;
    };
    println!("{} {}", r, x);
    if c {
        let mut cx = Context::from_waker(Waker::noop());
        let _ = Box::pin(fut).as_mut().poll(&mut cx);
    }
}

fn main() {
    let mut s = String::from("from_async");
    async_direct_capture(true, Some(1), &mut s);
}
