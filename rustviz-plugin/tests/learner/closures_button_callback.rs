struct Button {
    label: String,
    on_click: Box<dyn Fn(&str)>,
}
impl Button {
    fn click(&self) {
        (self.on_click)(&self.label);
    }
}

fn main() {
    let prefix = String::from("clicked");
    let button = Button {
        label: String::from("Save"),
        on_click: Box::new(move |label| println!("{prefix}: {label}")),
    };
    button.click();
    let Button { label, .. } = button;
    println!("{label}");
}
