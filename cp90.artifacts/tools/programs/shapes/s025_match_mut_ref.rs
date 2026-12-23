enum Light {
    On(u32),
    Off,
}

fn brighten(light: &mut Light) {
    match light {
        Light::On(level) => *level += 10,
        Light::Off => *light = Light::On(10),
    }
}
