// shape: misc: async fns whose future is dropped unpolled.
// Found by crtri (probes/src/p06_async.rs); class CR17.
async fn take(s: String) -> usize { s.len() }
async fn run() -> usize {
    let s = String::from("a");
    let n = take(s).await;
    n
}
fn main() {
    let f = run();
    drop(f);
}
