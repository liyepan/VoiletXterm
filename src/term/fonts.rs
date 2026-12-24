use gpui::App;
use std::borrow::Cow;

pub const BUNDLED_FONT_FAMILY: &str = "JetBrains Mono NL";

pub fn register_bundled_fonts(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../resources/fonts/JetBrainsMonoNL-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../../resources/fonts/JetBrainsMonoNL-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../../resources/fonts/JetBrainsMonoNL-SemiBold.ttf")),
        Cow::Borrowed(include_bytes!("../../resources/fonts/JetBrainsMonoNL-Bold.ttf")),
        Cow::Borrowed(include_bytes!("../../resources/fonts/JetBrainsMonoNL-Italic.ttf")),
        Cow::Borrowed(include_bytes!("../../resources/fonts/JetBrainsMonoNL-BoldItalic.ttf")),
    ];
    let _ = cx.text_system().add_fonts(fonts);
}
