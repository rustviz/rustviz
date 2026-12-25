// IntoFuture::into_future consumes fut where the keyword is written.
async fn plus(n: usize, arg: String) -> usize {
    let fut = async { arg.len() };
    n + fut.await
}
fn main() {}
