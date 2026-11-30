use crate::{
    config::{Config, Rgb},
    icon::{self, Level},
    usage::{self, Usage},
};
use tao::{
    event::Event,
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::macos::{ActivationPolicy, EventLoopExtMacOS as _},
};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

const QUIT_ID: &str = "quit";
const APPEND: &str = "appending to a fresh menu MUST succeed";
/// 18 pt at 2x.
const SIZE: u32 = 36;
/// Normal circles beside a coloured one, legible on light and dark menu bars.
const NORMAL_BESIDE_COLOUR: Rgb = Rgb([0x8e, 0x8e, 0x93]);

/// Runs the AppKit event loop on the main thread; `spawn` starts the poller.
pub fn run(config: Config, spawn: impl FnOnce(EventLoopProxy<Vec<Usage>>)) -> ! {
    let mut event_loop = EventLoopBuilder::<Vec<Usage>>::with_user_event().build();
    // Menu bar items only: no Dock icon or app menu.
    event_loop.set_activation_policy(ActivationPolicy::Accessory);
    spawn(event_loop.create_proxy());
    MenuEvent::set_event_handler(Some(|event: MenuEvent| {
        if event.id == QUIT_ID {
            std::process::exit(0);
        }
    }));
    let mut tray = None;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::UserEvent(usages) = event {
            show(&config, &mut tray, &usages);
        }
    })
}

/// One menu bar item with every provider's circle, left to right in `usages` order.
fn show(config: &Config, tray: &mut Option<TrayIcon>, usages: &[Usage]) {
    if usages.is_empty() {
        return;
    }
    // A template image lets macOS tint it for light and dark menu bars,
    // but tints the whole image, so it is used only while every circle is normal.
    let template = usages
        .iter()
        .all(|it| Level::of(it.percent(config.window), config) == Level::Normal);
    let (width, pixels) = icon::strip(usages, config, SIZE, |level| match level {
        Level::Normal => match template {
            true => Rgb([0; 3]),
            false => NORMAL_BESIDE_COLOUR,
        },
        _ => level.colour(&config.colours),
    });
    let icon = Icon::from_rgba(pixels, width, SIZE).expect("the strip MUST be width by SIZE");
    let tooltip = usages
        .iter()
        .map(|it| it.summary(config.window))
        .collect::<Vec<_>>()
        .join(" · ");
    let menu = Box::new(menu(usages));
    if let Some(tray) = tray {
        let set = match template {
            true => tray.set_icon_templated(Some(icon)),
            false => tray.set_icon(Some(icon)),
        };
        set.unwrap_or_else(|e| eprintln!("icon: {e}"));
        tray.set_tooltip(Some(tooltip))
            .unwrap_or_else(|e| eprintln!("tooltip: {e}"));
        tray.set_menu(Some(menu));
        return;
    }
    let builder = match template {
        true => TrayIconBuilder::new().with_icon_templated(icon),
        false => TrayIconBuilder::new().with_icon(icon),
    };
    match builder.with_tooltip(tooltip).with_menu(menu).build() {
        Ok(it) => *tray = Some(it),
        Err(e) => eprintln!("tray: {e}"),
    }
}

fn menu(usages: &[Usage]) -> Menu {
    let menu = Menu::new();
    let now = usage::now();
    for (ix, usage) in usages.iter().enumerate() {
        if ix > 0 {
            menu.append(&PredefinedMenuItem::separator()).expect(APPEND);
        }
        for row in usage.lines(now) {
            menu.append(&MenuItem::new(row, false, None)).expect(APPEND);
        }
    }
    let quit = MenuItem::with_id(QUIT_ID, "Quit Token Monitor", true, None);
    menu.append_items(&[&PredefinedMenuItem::separator(), &quit])
        .expect(APPEND);
    menu
}
