enum Step { Idle, Paused() }
impl Drop for Step { fn drop(&mut self) {} }
fn f() {
    let steps = [Step::Idle, Step::Paused()];
    drop(steps);
}
