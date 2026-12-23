enum Light {
    Off,
    On { level: u32 },
}

fn brighter(light: &mut Light) {
    match light {
        Light::Off => *light = Light::On { level: 1 },
        Light::On { level } => *level += 1,
    }
    if let Light::On { level } = light {
        println!("level {level}");
    }
}
