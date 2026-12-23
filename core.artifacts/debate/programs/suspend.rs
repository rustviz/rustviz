async fn pause() {}
pub async fn use_it(p: String) -> usize {
    let k = p.len();
    pause().await;
    let r = &p;
    pause().await;
    k + r.len()
}
