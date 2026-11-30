use crate::{
    BoxError,
    config::{Config, home},
    icon,
    usage::{self, Usage},
};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::BufWriter,
    path::{Path, PathBuf},
    sync::mpsc,
};
use zbus::{
    blocking::{Connection, connection},
    fdo, interface,
    object_server::SignalEmitter,
    zvariant::{ObjectPath, OwnedValue, Type, Value},
};

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
/// GNOME's panel icon size.
const SIZE: u32 = 16;

#[zbus::proxy(
    interface = "org.kde.StatusNotifierWatcher",
    default_service = "org.kde.StatusNotifierWatcher",
    default_path = "/StatusNotifierWatcher"
)]
trait Watcher {
    fn register_status_notifier_item(&self, service: &str) -> zbus::Result<()>;
}

/// SNI icon pixmaps: width, height and ARGB32 bytes in network order.
type Pixmaps = Vec<(i32, i32, Vec<u8>)>;

/// `org.kde.StatusNotifierItem` showing every provider's circle in one icon.
#[derive(Debug)]
struct Item {
    title: String,
    /// Absolute path to a PNG, or empty to use `pixmap`.
    // The GNOME AppIndicator extension draws pixmaps into a square,
    // but shows a wide PNG in a user-writable directory at its own size.
    // It draws a pixmap over that PNG, so only one of the two is set.
    icon_name: String,
    pixmap: Pixmaps,
}

fn pixmap(width: u32, rgba: &[u8]) -> Pixmaps {
    let (pixels, _) = rgba.as_chunks::<4>();
    let argb = pixels
        .iter()
        .flat_map(|&[r, g, b, a]| [a, r, g, b])
        .collect();
    let width = i32::try_from(width).expect("icon width MUST fit in i32");
    let height = i32::try_from(SIZE).expect("SIZE MUST fit in i32");
    vec![(width, height, argb)]
}

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        "token-monitor"
    }

    #[zbus(property)]
    fn title(&self) -> &str {
        &self.title
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }

    #[zbus(property)]
    fn icon_name(&self) -> &str {
        &self.icon_name
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Pixmaps {
        self.pixmap.clone()
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Pixmaps, String, String) {
        (String::new(), Vec::new(), self.title.clone(), String::new())
    }

    #[zbus(property)]
    fn menu(&self) -> ObjectPath<'_> {
        ObjectPath::from_static_str_unchecked(MENU_PATH)
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        true
    }

    fn activate(&self, _x: i32, _y: i32) {}

    fn secondary_activate(&self, _x: i32, _y: i32) {}

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: &str) {}

    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_title(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// `com.canonical.dbusmenu` with a flat menu:
/// one disabled row per line of usage, a separator between providers, then Quit.
#[derive(Debug, Default)]
struct Menu {
    rows: Vec<Row>,
    revision: u32,
}

#[derive(Debug)]
enum Row {
    Label(String),
    Separator,
}

impl Row {
    fn all(usages: &[Usage]) -> Vec<Self> {
        let now = usage::now();
        let mut rows = Vec::new();
        for (ix, usage) in usages.iter().enumerate() {
            if ix > 0 {
                rows.push(Self::Separator);
            }
            rows.extend(usage.lines(now).into_iter().map(Self::Label));
        }
        rows
    }
}

const ROOT_ID: i32 = 0;
const QUIT_ID: i32 = 1;
const SEPARATOR_ID: i32 = 2;
const FIRST_ROW_ID: i32 = 3;

type Props = HashMap<String, OwnedValue>;

fn separator() -> Props {
    Props::from([("type".into(), owned("separator"))])
}

fn owned(value: impl Into<Value<'static>>) -> OwnedValue {
    value
        .into()
        .try_into_owned()
        .expect("menu values MUST NOT contain file descriptors")
}

#[derive(Debug, Type, Value, serde::Serialize)]
struct Layout {
    id: i32,
    properties: Props,
    children: Vec<OwnedValue>,
}

impl Layout {
    fn leaf((id, properties): (i32, Props)) -> Self {
        Self {
            id,
            properties,
            children: Vec::new(),
        }
    }
}

impl Menu {
    fn items(&self) -> impl Iterator<Item = (i32, Props)> + '_ {
        let rows = (FIRST_ROW_ID..).zip(&self.rows).map(|(id, row)| {
            let props = match row {
                Row::Label(it) => Props::from([
                    ("label".into(), owned(it.clone())),
                    ("enabled".into(), owned(false)),
                ]),
                Row::Separator => separator(),
            };
            (id, props)
        });
        let tail = [
            (SEPARATOR_ID, separator()),
            (
                QUIT_ID,
                Props::from([
                    ("label".into(), owned("Quit Token Monitor")),
                    ("icon-name".into(), owned("application-exit")),
                ]),
            ),
        ];
        rows.chain(tail)
    }
}

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> fdo::Result<(u32, Layout)> {
        let mut items = self.items();
        let layout = match parent_id {
            ROOT_ID => Layout {
                id: ROOT_ID,
                properties: Props::from([("children-display".into(), owned("submenu"))]),
                children: match recursion_depth {
                    0 => Vec::new(),
                    _ => items.map(|it| owned(Layout::leaf(it))).collect(),
                },
            },
            _ => items
                .find(|(id, _)| *id == parent_id)
                .map(Layout::leaf)
                .ok_or_else(|| fdo::Error::InvalidArgs("unknown menu id".into()))?,
        };
        Ok((self.revision, layout))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, Props)> {
        self.items()
            .filter(|(id, _)| ids.is_empty() || ids.contains(id))
            .collect()
    }

    fn get_property(&self, id: i32, name: &str) -> fdo::Result<OwnedValue> {
        self.items()
            .find(|(it, _)| *it == id)
            .and_then(|(_, mut props)| props.remove(name))
            .ok_or_else(|| fdo::Error::InvalidArgs("unknown menu property".into()))
    }

    fn event(&self, id: i32, event_id: &str, _data: OwnedValue, _timestamp: u32) {
        if id == QUIT_ID && event_id == "clicked" {
            std::process::exit(0);
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, event_id, data, timestamp) in events {
            self.event(id, &event_id, data, timestamp);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;
}

/// One indicator for every provider, with the circles left to right in `usages` order.
#[derive(Default)]
pub struct Tray {
    conn: Option<Connection>,
    /// The PNG the indicator shows.
    png: Option<PathBuf>,
    serial: u64,
}

impl Tray {
    pub fn update(&mut self, config: &Config, usages: &[Usage]) -> zbus::Result<()> {
        if usages.is_empty() {
            return Ok(());
        }
        let (width, rgba) = icon::strip(usages, config, SIZE, |it| it.colour(&config.colours));
        // The extension caches icons by name, so each image gets a new file.
        self.serial += 1;
        let png = icon_dir().join(format!("{}-{}.png", std::process::id(), self.serial));
        let title = usages
            .iter()
            .map(|it| it.summary(config.window))
            .collect::<Vec<_>>()
            .join(" · ");
        let (item, png) = match write_png(&png, width, &rgba) {
            Ok(()) => {
                let item = Item {
                    title,
                    icon_name: png.display().to_string(),
                    pixmap: Vec::new(),
                };
                (item, Some(png))
            }
            Err(e) => {
                eprintln!("icon {}: {e}", png.display());
                let item = Item {
                    title,
                    icon_name: String::new(),
                    pixmap: pixmap(width, &rgba),
                };
                (item, None)
            }
        };
        let rows = Row::all(usages);
        let shown = match &self.conn {
            Some(conn) => refresh(conn, item, rows),
            None => serve(item, rows).map(|it| self.conn = Some(it)),
        };
        if let Some(old) = core::mem::replace(&mut self.png, png) {
            fs::remove_file(old).unwrap_or_else(|e| eprintln!("icon: {e}"));
        }
        shown
    }

    pub fn register_with_host(&self) {
        if let Some(conn) = &self.conn {
            register_with_host(conn).unwrap_or_else(|e| eprintln!("tray host: {e}"));
        }
    }
}

/// Where the GNOME AppIndicator extension treats icons as user-writable.
fn icon_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("token-monitor")
}

fn write_png(path: &Path, width: u32, rgba: &[u8]) -> Result<(), BoxError> {
    fs::create_dir_all(path.parent().expect("icon paths MUST have a parent"))?;
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, SIZE);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(())
}

fn serve(item: Item, rows: Vec<Row>) -> zbus::Result<Connection> {
    let conn = connection::Builder::session()?
        .serve_at(ITEM_PATH, item)?
        .serve_at(MENU_PATH, Menu { rows, revision: 0 })?
        .name(service_name())?
        .build()?;
    // Without a host yet, `watch_host` registers the item once one starts.
    register_with_host(&conn).unwrap_or_else(|e| eprintln!("tray host: {e}"));
    Ok(conn)
}

fn refresh(conn: &Connection, item: Item, rows: Vec<Row>) -> zbus::Result<()> {
    let server = conn.object_server();
    let item_ref = server.interface::<_, Item>(ITEM_PATH)?;
    *item_ref.get_mut() = item;
    let menu_ref = server.interface::<_, Menu>(MENU_PATH)?;
    let revision = {
        let mut menu = menu_ref.get_mut();
        menu.rows = rows;
        menu.revision += 1;
        menu.revision
    };
    zbus::block_on(async {
        let emitter = item_ref.signal_emitter();
        Item::new_icon(emitter).await?;
        Item::new_title(emitter).await?;
        Item::new_tool_tip(emitter).await?;
        Menu::layout_updated(menu_ref.signal_emitter(), revision, ROOT_ID).await
    })
}

fn service_name() -> String {
    format!("org.kde.StatusNotifierItem-{}-1", std::process::id())
}

fn register_with_host(conn: &Connection) -> zbus::Result<()> {
    WatcherProxyBlocking::new(conn)?.register_status_notifier_item(&service_name())
}

/// Sends whenever a tray host starts, e.g. after login or a GNOME Shell restart.
pub fn watch_host(started: mpsc::Sender<()>) -> zbus::Result<()> {
    let conn = Connection::session()?;
    let watcher = WatcherProxyBlocking::new(&conn)?;
    let changes = watcher.inner().receive_owner_changed()?;
    std::thread::spawn(move || {
        for owner in changes {
            if owner.is_some() && started.send(()).is_err() {
                return;
            }
        }
    });
    Ok(())
}
