enum Actor { Exit, Work(String) }
impl Drop for Actor {
    fn drop(&mut self) { let _ = self; }
}
fn cleanup() {
    let x = Actor::Exit;
}
