use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rquickjs::function::{Args, Func};
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{CatchResultExt, Context, Ctx, Function, Module, Object, Runtime};
use serde_json::{Value, json};

use crate::dom::{Dom, NodeId};
use crate::css::Screen;
use crate::selector::Selector;
use crate::style::{Styler, Styles};
use crate::theme::{Rgb, Scheme, Theme, parseColor};

const PAGE: &str = include_str!("../../runtime/page.html");
const DOM: &str = include_str!("../../runtime/dom.js");
const SPICETIFY: &str = include_str!("../../runtime/spicetify.js");
const KAWARP: &str = include_str!("../../runtime/kawarp.js");

// scripts compare this with the Spotify versions they support
const SPOTIFY_VERSION: &str = "1.3.5";

const MEMORY_LIMIT: usize = 64 << 20;
const STACK_LIMIT: usize = 512 << 10;
const START_LIMIT: Duration = Duration::from_millis(1000);
const CALL_LIMIT: Duration = Duration::from_millis(250);
// a theme that keeps running into the limit would freeze the window again and again
const MAX_TIMEOUTS: u32 = 3;

// what is playing, in the shape Spicetify.Player gives it to scripts
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub albumUri: String,
    pub cover: String,
    // the album's release date, such as 1994-05-10
    pub released: String,
    pub isEpisode: bool,
    pub isLocal: bool,
    pub playing: bool,
    pub progress: u32,
    pub duration: u32,
    pub volume: f32,
    pub shuffle: bool,
    // 0 off, 1 the context, 2 the song
    pub repeat: u8,
    pub heart: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    // the main colour of the cover of a song or album: answer with `Engine::settle`
    Color { id: u32, uri: String },
    // the pixels of a picture the script reads: answer with `Engine::settlePicture`
    Picture { id: u32, url: String },
    Notify { text: String, isError: bool },
    Command { name: String, args: Vec<Value> },
    OpenPage(String),
}

// something a script added to the interface
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    pub id: NodeId,
    // the name its style goes by, empty if the script gave it no id
    pub part: String,
    pub name: String,
    pub icon: Option<String>,
    pub text: String,
}

// a cover a script moves behind the page, as @kawarp/core does
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Warp {
    pub image: String,
    pub moving: bool,
    // the canvas it is drawn on, whose style tells how strongly
    pub part: String,
    // the colour its dark parts are drawn towards, and how far
    pub tint: [f32; 3],
    pub intensity: f32,
    pub saturation: f32,
}

// a picture as scripts may read it, small and already decoded
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    // four bytes a pixel, rows from the top
    pub rgba: Vec<u8>,
}

impl Picture {
    fn at(&self, x: f32, y: f32) -> [u8; 4] {
        if self.width == 0 || x < 0.0 || y < 0.0 || x >= 1.0 || y >= 1.0 {
            return [0; 4];
        }
        let (x, y) = ((x * self.width as f32) as usize, (y * self.height as f32) as usize);
        let start = (y * self.width + x) * 4;
        return self.rgba.get(start..start + 4).and_then(|pixel| pixel.try_into().ok()).unwrap_or([0; 4]);
    }
}

// covers a script may still read; it has no use for older ones
const MAX_PICTURES: usize = 8;
const MAX_CANVAS: usize = 512;
const MAX_STORAGE: usize = 2 << 20;

struct Shared {
    pictures: Vec<(String, Picture)>,
    canvases: HashMap<NodeId, Picture>,
    // the picture each canvas was drawn from, which stands for it wherever it is shown
    sources: HashMap<NodeId, String>,
    warp: Option<Warp>,
    // every script's text, to tell the pictures a theme brings from ones it makes up
    scripts: Vec<String>,
    dom: Dom,
    scheme: Scheme,
    themeName: String,
    player: Player,
    page: String,
    dark: bool,
    visible: bool,
    size: [f32; 3],
    storage: BTreeMap<String, String>,
    // whether that changed since it was last taken
    stored: bool,
    selectors: HashMap<String, Option<Selector>>,
    requests: Vec<Request>,
    // answers already known when the script asked
    ready: Vec<(u32, Result<Value, String>)>,
    log: Vec<String>,
    revision: u64,
    // goes up when the page itself changed, not only a style on it
    structure: u64,
    looks: u64,
}

pub struct Engine {
    context: Context,
    runtime: Runtime,
    shared: Rc<RefCell<Shared>>,
    deadline: Rc<Cell<Option<Instant>>>,
    timeouts: Cell<u32>,
    start: Instant,
    styler: RefCell<Styler>,
    styled: RefCell<Option<Styled>>,
    css: String,
    // the css the script added, as last read
    added: RefCell<String>,
}

// the styles last worked out, and what they were worked out from
struct Styled {
    looks: u64,
    structure: u64,
    screen: Screen,
    styles: Arc<Styles>,
}

struct Modules(Rc<RefCell<Shared>>);

impl Resolver for Modules {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        // the only library themes import so far; the app draws its effect itself
        if name.contains("@kawarp/core") {
            return Ok("kawarp".to_string());
        }
        self.0.borrow_mut().log.push(format!("blocked import of {name}"));
        return Err(rquickjs::Error::new_resolving(base, name));
    }
}

struct Library;

impl Loader for Library {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        return Module::declare(ctx.clone(), name, KAWARP);
    }
}

impl Engine {
    pub fn new(theme: &Theme, scheme: Option<&str>, dark: bool, player: Player) -> Result<Self, String> {
        let shared = Rc::new(RefCell::new(Shared {
            dom: Dom::parse(PAGE),
            scheme: theme.scheme(scheme),
            themeName: theme.name.clone(),
            player,
            page: "/".to_string(),
            dark,
            visible: true,
            size: [1280.0, 800.0, 1.0],
            storage: theme.storage.clone(),
            stored: false,
            selectors: HashMap::new(),
            requests: Vec::new(),
            ready: Vec::new(),
            pictures: Vec::new(),
            canvases: HashMap::new(),
            sources: HashMap::new(),
            warp: None,
            scripts: theme.scripts.iter().map(|script| script.source.clone()).collect(),
            log: Vec::new(),
            revision: 1,
            structure: 1,
            looks: 1,
        }));
        let runtime = Runtime::new().map_err(|error| error.to_string())?;
        runtime.set_memory_limit(MEMORY_LIMIT);
        runtime.set_max_stack_size(STACK_LIMIT);
        runtime.set_loader(Modules(shared.clone()), Library);
        let deadline: Rc<Cell<Option<Instant>>> = Rc::default();
        let limit = deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || limit.get().is_some_and(|limit| Instant::now() > limit))));
        let context = Context::full(&runtime).map_err(|error| error.to_string())?;

        let host = shared.clone();
        context
            .with(|ctx| {
                let bridge = move |op: String, args: String| host.borrow_mut().answer(&op, &args);
                ctx.globals().set("__host", Func::from(bridge))
            })
            .map_err(|error| error.to_string())?;

        let styler = RefCell::new(Styler::new(&theme.css));
        let engine = Self {
            context, runtime, shared, deadline, timeouts: Cell::new(0), start: Instant::now(), styler, styled: RefCell::default(),
            css: theme.css.clone(), added: RefCell::default(),
        };
        engine.evaluate("dom.js", DOM, START_LIMIT)?;
        engine.evaluate("spicetify.js", SPICETIFY, START_LIMIT)?;
        for script in &theme.scripts {
            // like a page, one broken script does not stop the next
            if let Err(error) = engine.evaluate(&script.name, &script.source, START_LIMIT) {
                engine.shared.borrow_mut().log.push(error);
            }
        }
        engine.runJobs();
        return Ok(engine);
    }

    fn evaluate(&self, name: &str, source: &str, limit: Duration) -> Result<(), String> {
        self.deadline.set(Some(Instant::now() + limit));
        let result = self.context.with(|ctx| {
            let mut options = rquickjs::context::EvalOptions::default();
            options.strict = false;
            options.filename = Some(name.to_string());
            ctx.eval_with_options::<(), _>(source, options).catch(&ctx).map_err(|error| format!("{name}: {error}"))
        });
        self.deadline.set(None);
        return result;
    }

    fn call<T>(&self, name: &str, fill: impl for<'js> FnOnce(&Ctx<'js>, &mut Args<'js>) -> rquickjs::Result<()>, read: impl for<'js> FnOnce(rquickjs::Value<'js>) -> T) -> Option<T> {
        if self.isStopped() {
            return None;
        }
        let limit = Instant::now() + CALL_LIMIT;
        self.deadline.set(Some(limit));
        let result = self.context.with(|ctx| {
            let run = || -> rquickjs::Result<rquickjs::Value> {
                let fast: Object = ctx.globals().get("__fast")?;
                let function: Function = fast.get(name)?;
                let mut args = Args::new(ctx.clone(), 8);
                fill(&ctx, &mut args)?;
                function.call_arg(args)
            };
            run().catch(&ctx).map(read).map_err(|error| format!("{name}: {error}"))
        });
        self.deadline.set(None);
        if Instant::now() > limit {
            self.timeouts.set(self.timeouts.get() + 1);
            if self.isStopped() {
                self.shared.borrow_mut().log.push("the theme's script was stopped: it kept taking too long".to_string());
            }
        }
        return match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.shared.borrow_mut().log.push(error);
                None
            }
        };
    }

    // promises, and the answers that were already known when the script asked
    fn runJobs(&self) {
        loop {
            while !self.isStopped() && self.runtime.is_job_pending() {
                let limit = Instant::now() + CALL_LIMIT;
                self.deadline.set(Some(limit));
                let failed = self.context.with(|ctx| ctx.drain_jobs().is_err());
                self.deadline.set(None);
                if failed && Instant::now() > limit {
                    self.timeouts.set(self.timeouts.get() + 1);
                }
            }
            let ready = std::mem::take(&mut self.shared.borrow_mut().ready);
            if ready.is_empty() || self.isStopped() {
                return;
            }
            for (id, answer) in ready {
                match answer {
                    Ok(value) => self.settleRaw(id, true, &value.to_string()),
                    Err(reason) => self.settleRaw(id, false, &reason),
                }
            }
        }
    }

    fn settleRaw(&self, id: u32, ok: bool, text: &str) {
        self.call("settle", |_, args| { args.push_arg(id)?; args.push_arg(ok)?; args.push_arg(text) }, |_| ());
    }

    fn event(&self, name: &str, argument: &str) {
        self.call(name, |_, args| args.push_arg(argument), |_| ());
        self.runJobs();
    }

    pub fn isStopped(&self) -> bool {
        return self.timeouts.get() >= MAX_TIMEOUTS;
    }

    // runs the timers that are due; answers when the next one is, none if the script sleeps
    pub fn tick(&self, painting: bool) -> Option<Duration> {
        let now = self.start.elapsed().as_secs_f64() * 1000.0;
        let wait = self.call(
            "tick",
            |_, args| { args.push_arg(now)?; args.push_arg(painting) },
            |value| value.as_number().unwrap_or(-1.0),
        );
        self.runJobs();
        return wait.filter(|wait| *wait >= 0.0).map(|wait| Duration::from_secs_f64(wait / 1000.0));
    }

    pub fn settle(&self, id: u32, answer: Result<Value, String>) {
        match answer {
            Ok(value) => self.settleRaw(id, true, &value.to_string()),
            Err(reason) => self.settleRaw(id, false, &reason),
        }
        self.runJobs();
    }

    // the picture a script asked for, none if it may not have it or it could not be read
    pub fn settlePicture(&self, id: u32, url: &str, picture: Option<Picture>) {
        let Some(picture) = picture.filter(|picture| picture.width > 0 && picture.rgba.len() == picture.width * picture.height * 4) else {
            self.settle(id, Err("no such picture".to_string()));
            return;
        };
        let size = json!([picture.width, picture.height]);
        {
            let mut shared = self.shared.borrow_mut();
            shared.pictures.retain(|(known, _)| known != url);
            shared.pictures.push((url.to_string(), picture));
            if shared.pictures.len() > MAX_PICTURES {
                shared.pictures.remove(0);
            }
        }
        self.settle(id, Ok(size));
    }

    // a cover's colour under the name Spicetify's extractor gives the most used one
    pub fn settleColor(&self, id: u32, [r, g, b]: Rgb) {
        self.settle(id, Ok(json!({ "VIBRANT": format!("#{r:02x}{g:02x}{b:02x}") })));
    }

    pub fn setPlayer(&self, player: Player) {
        let old = std::mem::replace(&mut self.shared.borrow_mut().player, player);
        let (newSong, toggled) = {
            let shared = self.shared.borrow();
            (old.uri != shared.player.uri, old.playing != shared.player.playing)
        };
        if newSong {
            self.event("playerEvent", "songchange");
        }
        if toggled {
            self.event("playerEvent", "onplaypause");
        }
    }

    pub fn wantsProgress(&self) -> bool {
        return self.call("listens", |_, args| args.push_arg("onprogress"), |value| value.as_bool()).flatten().unwrap_or(false);
    }

    pub fn sendProgress(&self, progress: u32) {
        self.shared.borrow_mut().player.progress = progress;
        self.event("playerEvent", "onprogress");
    }

    pub fn setDark(&self, dark: bool) {
        if std::mem::replace(&mut self.shared.borrow_mut().dark, dark) != dark {
            self.call("mediaChanged", |_, _| Ok(()), |_| ());
            self.runJobs();
        }
    }

    pub fn setVisible(&self, visible: bool) {
        if std::mem::replace(&mut self.shared.borrow_mut().visible, visible) != visible {
            self.event("windowEvent", "visibilitychange");
        }
    }

    pub fn setSize(&self, width: f32, height: f32, scale: f32) {
        if std::mem::replace(&mut self.shared.borrow_mut().size, [width, height, scale]) != [width, height, scale] {
            self.event("windowEvent", "resize");
        }
    }

    // what the script added inside a part: buttons, and lines of text
    pub fn extras(&self, part: &str) -> Vec<Extra> {
        let shared = self.shared.borrow();
        let dom = &shared.dom;
        let Some(place) = Selector::parse(&format!("[data-part=\"{part}\"]")).and_then(|selector| selector.query(dom, dom.root(), false).first().copied()) else {
            return Vec::new();
        };
        let icons = Selector::parse("svg");
        return dom.elementChildren(place).filter(|id| dom.isAdded(*id)).take(8).map(|id| {
            let node = dom.node(id);
            let text = |name: &str| node.and_then(|node| node.attribute(name)).filter(|text| !text.is_empty()).map(str::to_string);
            let icon = icons.as_ref().and_then(|icons| icons.query(dom, id, false).first().map(|icon| dom.outerHtml(*icon)));
            return Extra {
                id,
                part: text("id").map(|id| format!("#{id}")).unwrap_or_default(),
                name: text("aria-label").or_else(|| text("title")).unwrap_or_default(),
                icon,
                text: dom.textOf(id).split_whitespace().collect::<Vec<_>>().join(" "),
            };
        }).collect();
    }

    pub fn warp(&self) -> Option<Warp> {
        return self.shared.borrow().warp.clone().filter(|warp| !warp.image.is_empty());
    }

    // whether a picture's address is written in the theme itself. one a script puts together could
    // carry what is playing to any server, so those are not loaded
    pub fn brings(&self, url: &str) -> bool {
        return self.css.contains(url) || self.shared.borrow().scripts.iter().any(|script| script.contains(url));
    }

    // whether a script asks for the playing cover, which most do to draw it themselves
    pub fn readsCovers(&self) -> bool {
        let names = ["image_xlarge_url", "image_large_url", "image_url", "albumArt", "coverArt"];
        return self.shared.borrow().scripts.iter().any(|script| names.iter().any(|name| script.contains(name)));
    }

    pub fn clickNode(&self, id: NodeId) {
        self.call("nodeEvent", |_, args| { args.push_arg(id)?; args.push_arg("click")?; args.push_arg("{}") }, |_| ());
        self.runJobs();
    }

    pub fn click(&self, selector: &str) -> bool {
        let id = {
            let shared = self.shared.borrow();
            Selector::parse(selector).and_then(|selector| selector.query(&shared.dom, shared.dom.root(), false).first().copied())
        };
        if let Some(id) = id {
            self.clickNode(id);
        }
        return id.is_some();
    }

    // runs a line in the page, for trying things
    pub fn eval(&self, source: &str) {
        if let Err(error) = self.evaluate("eval", source, CALL_LIMIT) {
            self.shared.borrow_mut().log.push(error);
        }
    }

    // goes up when a style or the page changed, so nothing is read again before that
    pub fn revision(&self) -> u64 {
        return self.shared.borrow().revision;
    }

    // the scheme's colours with what the script wrote over them
    pub fn colors(&self) -> BTreeMap<String, Rgb> {
        let shared = self.shared.borrow();
        let root = shared.dom.root();
        let mut colors = shared.scheme.colors.clone();
        for (name, value) in shared.dom.node(root).map(|node| node.style.as_slice()).unwrap_or_default() {
            let name = name.strip_prefix("--spice-").filter(|name| !name.starts_with("rgb-"));
            if let (Some(name), Some(rgb)) = (name, parseColor(value)) {
                colors.insert(name.to_string(), rgb);
            }
        }
        return colors;
    }

    // whether the scheme or the script gives this colour, rather than Spicetify's defaults
    pub fn sets(&self, name: &str) -> bool {
        let shared = self.shared.borrow();
        return !shared.scheme.missing.iter().any(|missing| missing == name)
            || shared.dom.style(shared.dom.root(), &format!("--spice-{name}")).is_some();
    }

    // every part's style; the same answer costs nothing until something changes
    pub fn styles(&self) -> Arc<Styles> {
        let shared = self.shared.borrow();
        let screen = Screen { width: shared.size[0], height: shared.size[1], dark: shared.dark };
        let mut styled = self.styled.borrow_mut();
        let mut styler = self.styler.borrow_mut();
        if let Some(last) = styled.as_ref() {
            if last.looks == shared.looks && last.screen == screen {
                return last.styles.clone();
            }
            if last.structure != shared.structure {
                styler.forget();
            }
        }
        if styled.as_ref().is_none_or(|last| last.structure != shared.structure) {
            let added = shared.dom.styleSheets();
            if added != *self.added.borrow() {
                *styler = Styler::new(&format!("{}\n{added}", self.css));
                *self.added.borrow_mut() = added;
            }
        }
        let mut styles = styler.styles(&shared.dom, screen, &|name| shared.computed(shared.dom.root(), name));
        let scheme = |name: &str| shared.computed(shared.dom.root(), &format!("--spice-{name}")).and_then(|value| crate::value::color(&value));
        styles.joinPanels();
        styles.clearPanels(&[("sidebar", scheme("sidebar")), ("player", scheme("player")), ("top-bar", scheme("main"))]);
        let styles = Arc::new(styles);
        *styled = Some(Styled { looks: shared.looks, structure: shared.structure, screen, styles: styles.clone() });
        return styles;
    }

    pub fn style(&self, selector: &str, name: &str) -> Option<String> {
        let shared = self.shared.borrow();
        let id = Selector::parse(selector)?.query(&shared.dom, shared.dom.root(), false).first().copied()?;
        return shared.dom.style(id, name).map(str::to_string);
    }

    pub fn rootStyle(&self, name: &str) -> Option<String> {
        let shared = self.shared.borrow();
        return shared.dom.style(shared.dom.root(), name).map(str::to_string);
    }

    pub fn text(&self, selector: &str) -> Option<String> {
        let shared = self.shared.borrow();
        let id = Selector::parse(selector)?.query(&shared.dom, shared.dom.root(), false).first().copied()?;
        return Some(shared.dom.textOf(id));
    }

    pub fn takeRequests(&self) -> Vec<Request> {
        return std::mem::take(&mut self.shared.borrow_mut().requests);
    }

    // what the script keeps for its next run, when that changed
    pub fn takeStorage(&self) -> Option<BTreeMap<String, String>> {
        let mut shared = self.shared.borrow_mut();
        return std::mem::take(&mut shared.stored).then(|| shared.storage.clone());
    }

    pub fn takeLog(&self) -> Vec<String> {
        return std::mem::take(&mut self.shared.borrow_mut().log);
    }

    pub fn memory(&self) -> usize {
        return self.runtime.memory_usage().memory_used_size as usize;
    }
}

impl Shared {
    fn select(&mut self, selector: &str) -> Option<Selector> {
        // scripts repeat the same few selectors
        if self.selectors.len() > 512 {
            self.selectors.clear();
        }
        return self.selectors.entry(selector.to_string()).or_insert_with(|| Selector::parse(selector)).clone();
    }

    fn computed(&self, id: NodeId, name: &str) -> Option<String> {
        let mut current = Some(id);
        while let Some(id) = current {
            if let Some(value) = self.dom.style(id, name) {
                return Some(value.to_string());
            }
            current = self.dom.node(id)?.parent;
        }
        let color = name.strip_prefix("--spice-")?;
        if let Some([r, g, b]) = color.strip_prefix("rgb-").and_then(|name| self.scheme.colors.get(name)) {
            return Some(format!("{r},{g},{b}"));
        }
        return self.scheme.colors.get(color).map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
    }

    fn playerState(&self) -> Value {
        let player = &self.player;
        let item = json!({
            "uri": player.uri,
            "name": player.title,
            "type": if player.isEpisode { "episode" } else { "track" },
            "isLocal": player.isLocal,
            "metadata": {
                "title": player.title,
                "artist_name": player.artist,
                "album_title": player.album,
                "album_uri": player.albumUri,
                "image_url": player.cover,
                "image_large_url": player.cover,
                "image_xlarge_url": player.cover,
            },
        });
        return json!({
            // nothing playing is no item at all, as in Spotify
            "data": if player.uri.is_empty() { Value::Null } else { json!({ "item": item }) },
            "progress": player.progress,
            "duration": player.duration,
            "playing": player.playing,
            "volume": player.volume,
            "shuffle": player.shuffle,
            "repeat": player.repeat,
            "heart": player.heart,
        });
    }

    // every question and order a script can give; none means undefined
    fn answer(&mut self, op: &str, args: &str) -> Option<String> {
        let args: Vec<Value> = serde_json::from_str(args).unwrap_or_default();
        let text = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default();
        let number = |i: usize| args.get(i).and_then(Value::as_u64).unwrap_or_default() as u32;
        let id = number(0);
        let reply = match op {
            "node.root" => json!(self.dom.root()),
            "node.tag" => json!(self.dom.node(id).map(|node| if node.isElement() { node.tag.as_str() } else { "#text" }).unwrap_or_default()),
            "node.create" => json!(self.dom.create(text(0))),
            "node.createText" => json!(self.dom.createText(text(0))),
            "node.query" => {
                let root = if id == 0 { self.dom.root() } else { id };
                let all = args.get(2).and_then(Value::as_bool).unwrap_or(false);
                json!(self.select(text(1)).map(|selector| selector.query(&self.dom, root, all)).unwrap_or_default())
            }
            "node.matches" => json!(self.select(text(1)).is_some_and(|selector| selector.matches(&self.dom, id, None))),
            "node.children" => json!(self.dom.elementChildren(id).collect::<Vec<_>>()),
            "node.parent" => json!(self.dom.node(id).and_then(|node| node.parent).unwrap_or(0)),
            "node.text" => json!(self.dom.textOf(id)),
            "node.html" => json!(self.dom.html(id)),
            "node.attr" => json!(self.dom.node(id)?.attribute(text(1))?),
            "node.childNodes" => json!(self.dom.node(id).map(|node| node.children.clone()).unwrap_or_default()),
            "node.outerHtml" => json!(self.dom.outerHtml(id)),
            "node.attrNames" => {
                json!(self.dom.node(id).map(|node| node.attributes.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>()).unwrap_or_default())
            }
            "window.hidden" => json!(!self.visible),
            "storage.clear" => {
                self.storage.clear();
                self.stored = true;
                return None;
            }
            "node.rect" => json!([0, 0, 0, 0]),
            "node.setText" | "node.setHtml" | "node.setAttr" | "node.removeAttr" | "node.insert" | "node.remove" => {
                // many themes write the song's time every second: words for other words change no style
                if op == "node.setText" {
                    let words = self.dom.node(id).is_some_and(|node| node.tag != "style" && node.children.len() == 1 && self.dom.elementChildren(id).next().is_none());
                    let old = self.dom.textOf(id);
                    if old == text(1) {
                        return None;
                    }
                    if words && !old.is_empty() && !text(1).is_empty() {
                        self.dom.setText(id, text(1));
                        self.revision += 1;
                        return None;
                    }
                }
                if op == "node.setAttr" && self.dom.node(id).is_some_and(|node| node.attribute(text(1)) == Some(text(2))) {
                    return None;
                }
                match op {
                    "node.setText" => self.dom.setText(id, text(1)),
                    "node.setHtml" => self.dom.setHtml(id, text(1)),
                    "node.setAttr" => self.dom.setAttribute(id, text(1), text(2)),
                    "node.removeAttr" => self.dom.removeAttribute(id, text(1)),
                    "node.insert" => self.dom.insert(id, number(1), number(2)),
                    _ => self.dom.remove(id),
                }
                self.revision += 1;
                self.structure += 1;
                self.looks += 1;
                return None;
            }
            "style.set" | "style.remove" => {
                let value = (op == "style.set").then(|| text(2));
                if self.dom.setStyle(id, text(1), value) {
                    self.revision += 1;
                    // where something floats says nothing about how the app's own parts look
                    if !matches!(text(1), "left" | "top" | "right" | "bottom") {
                        self.looks += 1;
                    }
                }
                return None;
            }
            "style.get" => json!(self.dom.style(id, text(1))?),
            "style.computed" => json!(self.computed(id, text(1))?),
            "media.matches" => {
                let query = text(0);
                json!((query.contains("dark") && self.dark) || (query.contains("light") && !self.dark))
            }
            "window.size" => json!(self.size),
            "storage.get" => json!(self.storage.get(text(0))?),
            "storage.set" => {
                let size: usize = self.storage.iter().map(|(key, value)| key.len() + value.len()).sum();
                if size + text(1).len() <= MAX_STORAGE && self.storage.get(text(0)).map(String::as_str) != Some(text(1)) {
                    self.storage.insert(text(0).to_string(), text(1).to_string());
                    self.stored = true;
                }
                return None;
            }
            "storage.remove" => {
                self.stored |= self.storage.remove(text(0)).is_some();
                return None;
            }
            "theme.config" => json!({
                "current_theme": self.themeName, "color_scheme": self.scheme.name, "extensions": [], "custom_apps": [],
                "version": "2.0.0",
            }),
            "app.version" => json!(SPOTIFY_VERSION),
            // reads as a current Spotify, so themes take their path for its new layout
            "app.versionInt" => json!(130_500_000),
            "page.path" => json!(self.page),
            "page.open" => {
                self.requests.push(Request::OpenPage(text(0).to_string()));
                return None;
            }
            "player.state" => self.playerState(),
            "player.command" => {
                let rest = args.get(1..).unwrap_or_default().to_vec();
                self.requests.push(Request::Command { name: text(0).to_string(), args: rest });
                return None;
            }
            "color.extract" => {
                self.requests.push(Request::Color { id, uri: text(1).to_string() });
                return None;
            }
            "notify" => {
                let isError = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                self.requests.push(Request::Notify { text: text(0).to_string(), isError });
                return None;
            }
            "log" => {
                self.log.push(format!("{}: {}", text(0), text(1)));
                return None;
            }
            // no network or library access for scripts yet: the theme takes its own fallback
            "image.load" => {
                self.requests.push(Request::Picture { id, url: text(1).to_string() });
                return None;
            }
            "canvas.draw" => {
                let place: Vec<f32> = args.iter().map(|arg| arg.as_f64().unwrap_or(0.0) as f32).collect();
                let (width, height) = (number(1) as usize, number(2) as usize);
                let picture = self.pictures.iter().find(|(url, _)| url == text(3)).map(|(_, picture)| picture)?;
                if width == 0 || height == 0 || width > MAX_CANVAS || height > MAX_CANVAS || place.len() < 8 {
                    return None;
                }
                let [left, top, across, down] = [place[4], place[5], place[6].max(0.01), place[7].max(0.01)];
                let mut canvas = Picture { width, height, rgba: Vec::with_capacity(width * height * 4) };
                for i in 0..width * height {
                    let (x, y) = ((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
                    canvas.rgba.extend(picture.at((x - left) / across, (y - top) / down));
                }
                if self.canvases.len() > MAX_PICTURES {
                    self.canvases.clear();
                    self.sources.clear();
                }
                self.sources.insert(id, text(3).to_string());
                self.canvases.insert(id, canvas);
                return None;
            }
            "canvas.pixels" => {
                let (left, top) = (number(1) as usize, number(2) as usize);
                let (width, height) = ((number(3) as usize).min(MAX_CANVAS), (number(4) as usize).min(MAX_CANVAS));
                let canvas = self.canvases.get(&id);
                let mut pixels: Vec<u8> = Vec::with_capacity(width * height * 4);
                for y in top..top + height {
                    for x in left..left + width {
                        let pixel = canvas.filter(|canvas| x < canvas.width && y < canvas.height).map(|canvas| {
                            let start = (y * canvas.width + x) * 4;
                            [canvas.rgba[start], canvas.rgba[start + 1], canvas.rgba[start + 2], canvas.rgba[start + 3]]
                        });
                        pixels.extend(pixel.unwrap_or([0; 4]));
                    }
                }
                json!(pixels)
            }
            "canvas.url" => json!(self.sources.get(&id)?),
            "canvas.clear" => {
                self.canvases.remove(&id);
                return None;
            }
            "fetch" | "cosmos.get" => {
                // the one question to Spotify many themes ask, answered from what the app knows
                let album = op == "fetch" && text(1).starts_with("https://api-partner.spotify.com/") && text(3).contains("getAlbum");
                let answer = if album && !self.player.released.is_empty() && text(3).contains(&self.player.albumUri) {
                    // old albums only have a year; noon keeps the day the same everywhere
                    let day = format!("{}-01-01", self.player.released).chars().take(10).collect::<String>();
                    let day = if self.player.released.len() == 10 { self.player.released.clone() } else if self.player.released.len() == 7 { format!("{}-01", self.player.released) } else { day };
                    let date = json!({ "isoString": format!("{day}T12:00:00Z") });
                    let body = json!({ "data": { "albumUnion": { "name": self.player.album, "date": date } } });
                    Ok(json!({ "status": 200, "body": body.to_string() }))
                } else {
                    Err(format!("not available: {}", text(1)))
                };
                self.ready.push((id, answer));
                return None;
            }
            "warp.image" => {
                self.ready.push((id, Ok(json!(true))));
                let part = self.dom.node(number(1)).and_then(|node| node.attribute("id")).map(|id| format!("#{id}")).unwrap_or_default();
                let warp = self.warp.get_or_insert_default();
                (warp.image, warp.part) = (text(2).to_string(), part);
                self.revision += 1;
                return None;
            }
            "warp.set" => {
                let set = args.get(1)?;
                let part = |value: f64| (value as f32).clamp(0.0, 1.0);
                let warp = self.warp.get_or_insert_with(|| Warp { tint: [0.157, 0.157, 0.235], intensity: 0.15, saturation: 1.5, ..Warp::default() });
                if let Some(color) = set["tintColor"].as_array() {
                    warp.tint = std::array::from_fn(|i| color.get(i).and_then(Value::as_f64).map(part).unwrap_or(0.0));
                }
                warp.intensity = set["tintIntensity"].as_f64().map(part).unwrap_or(warp.intensity);
                warp.saturation = set["saturation"].as_f64().map(|value| value.clamp(0.0, 3.0) as f32).unwrap_or(warp.saturation);
                self.revision += 1;
                return None;
            }
            "warp.run" => {
                self.warp.get_or_insert_default().moving = args.get(1).and_then(Value::as_bool).unwrap_or(false);
                self.revision += 1;
                return None;
            }
            _ => return None,
        };
        return Some(reply.to_string());
    }
}
