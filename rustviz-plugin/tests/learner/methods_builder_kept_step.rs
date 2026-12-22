#[derive(Debug, Default)]
struct Window {
    title: String,
    size: (u32, u32),
}
struct WindowBuilder {
    window: Window,
}
impl WindowBuilder {
    fn title(&mut self, t: &str) -> &mut WindowBuilder {
        self.window.title = t.to_owned();
        self
    }
    fn size(&mut self, w: u32, h: u32) -> &mut WindowBuilder {
        self.window.size = (w, h);
        self
    }
    fn build(self) -> Window {
        self.window
    }
}
fn main() {
    let mut builder = WindowBuilder { window: Window::default() };
    let step = builder.title("Paint");
    step.size(800, 600);
    let window = builder.build();
    println!("{window:?}");
}
