use crate::{
    config::{Config, Rgb},
    icon::{self, Level},
    usage::{self, Usage},
};
use std::collections::HashMap;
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
    let mut trays = HashMap::new();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::UserEvent(usages) = event {
            for usage in &usages {
                show(&config, &mut trays, usage);
            }
        }
    })
}

fn show(config: &Config, trays: &mut HashMap<&'static str, TrayIcon>, usage: &Usage) {
    let percent = usage.percent(config.window);
    let level = Level::of(percent, config);
    // The normal state is a template image, so macOS tints it for light and dark menu bars.
    let template = level == Level::Normal;
    let colour = match template {
        true => Rgb([0; 3]),
        false => level.colour(&config.colours),
    };
    let pixels = icon::render(percent, colour, SIZE, usage.reading.is_err());
    let icon = Icon::from_rgba(pixels, SIZE, SIZE).expect("the icon MUST be SIZE square");
    let tooltip = usage.summary(config.window);
    let menu = Box::new(menu(usage));
    if let Some(tray) = trays.get(usage.provider) {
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
    let built = builder.with_tooltip(tooltip).with_menu(menu).build();
    match built {
        Ok(it) => {
            trays.insert(usage.provider, it);
        }
        Err(e) => eprintln!("tray: {e}"),
    }
}

fn menu(usage: &Usage) -> Menu {
    let menu = Menu::new();
    for row in usage.lines(usage::now()) {
        menu.append(&MenuItem::new(row, false, None)).expect(APPEND);
    }
    let quit = MenuItem::with_id(QUIT_ID, "Quit Token Monitor", true, None);
    menu.append_items(&[&PredefinedMenuItem::separator(), &quit])
        .expect(APPEND);
    menu
}
