#![feature(thread_local)]
#[thread_local] static TEXT: String = String::new();
pub fn len() -> usize { let r = &TEXT; r.len() }

pub async fn keep(s: String, c: bool) {
    if c { drop(s); }
    std::future::pending::<()>().await;
}
