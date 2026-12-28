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
use crate::layout::{self, Fonts, Hit, Rect, Scene, Stage};
use crate::selector::Selector;
use crate::style::{Styler, Styles};
use crate::theme::{Rgb, Scheme, Script, Theme, parseColor};

const PAGE: &str = include_str!("../../runtime/page.html");
const DOM: &str = include_str!("../../runtime/dom.js");
const SPICETIFY: &str = include_str!("../../runtime/spicetify.js");
const KAWARP: &str = include_str!("../../runtime/kawarp.js");
// what an extension gets besides: React by another name, and the rest of Spicetify
const LIBRARIES: [(&str, &str); 4] = [
    ("preact.js", include_str!("../../runtime/lib/preact.js")),
    ("hooks.js", include_str!("../../runtime/lib/hooks.js")),
    ("compat.js", include_str!("../../runtime/lib/compat.js")),
    ("extension.js", include_str!("../../runtime/extension.js")),
];
const PAGE_CSS: &str = include_str!("../../runtime/page.css");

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
    pub explicit: bool,
    // each one's name and address
    pub artists: Vec<(String, String)>,
    // the playlist or album it plays from, and that one's name
    pub contextUri: String,
    pub contextName: String,
    // what was put in the queue by hand, and what comes after it
    pub queued: Arc<[Song]>,
    pub next: Arc<[Song]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: String,
    pub duration: u32,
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
    // Spotify's public address for data, asked with the account's own sign-in: answer with `Engine::settle`
    Spotify { id: u32, path: String },
    // which of these are saved: answer with a list of booleans
    Saved { id: u32, uris: Vec<String> },
    // another server: answer with { status, body, headers }, or for code only { body }
    Web { id: u32, url: String, method: String, headers: Vec<(String, String)>, body: Option<String>, isScript: bool },
    Copy(String),
    OpenWeb(String),
}

// what the app knows of the account, as the extensions' own calls give it
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    // playlists and folders, the way `RootlistAPI.getContents` nests them
    pub playlists: Value,
    pub local: Vec<String>,
    pub user: Value,
    pub locale: String,
}

#[derive(Clone, Debug)]
pub struct Extension {
    pub script: Script,
    pub isModule: bool,
    pub storage: BTreeMap<String, String>,
}

// an entry an extension put in one of the app's menus
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Entry {
    pub id: u32,
    pub name: String,
    pub icon: String,
    pub disabled: bool,
    pub checked: Option<bool>,
    pub children: Option<Vec<Entry>>,
}

// a button an extension put in the top bar, the player bar, or beside the song's name
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
pub struct Button {
    pub place: String,
    pub node: NodeId,
    pub label: String,
    pub icon: String,
    pub disabled: bool,
    pub active: bool,
}

// what the pointer did
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pointer {
    pub at: [f32; 2],
    pub moved: bool,
    pub pressed: bool,
    pub released: bool,
    pub clicked: bool,
    pub twice: bool,
    // the right button
    pub asked: bool,
    // the keys held with it
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    // whether nothing of the app lies over what the extension drew
    pub onTop: bool,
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
// what a script may have the app hold for it, outside its own memory, and how much it may write before that is looked at
const MAX_HELD: usize = 64 << 20;
const MAX_WRITTEN: usize = 48 << 20;
// nodes made before the ones nobody can reach are looked for
const MANY_NODES: usize = 6000;
const MAX_REQUESTS: usize = 2000;
const MAX_LOG: usize = 500;
// how long after a click or a key an extension may do what only its user should start
const GESTURE: Duration = Duration::from_secs(3);

// what it takes to draw an extension's own nodes
struct Painter {
    fonts: Rc<dyn Fonts>,
    styler: Styler,
    // the css it was made from
    css: String,
    scene: Arc<Scene>,
    // what the scene was worked out from
    seen: Option<(u64, u64, Screen, u64)>,
    structure: u64,
    // goes up when something scrolls, moves on screen or is pointed at
    moves: u64,
    places: HashMap<NodeId, Rect>,
    scrolled: HashMap<NodeId, [f32; 2]>,
    pictures: HashMap<String, [f32; 2]>,
    values: HashMap<NodeId, String>,
    // where the app drew the extension's own buttons
    buttons: HashMap<NodeId, Rect>,
    // how far the app's own page is scrolled, and how far it can be
    page: [f32; 2],
}

struct Shared {
    painter: Option<Painter>,
    start: Instant,
    // when the script that is running has to be done
    deadline: Rc<Cell<Option<Instant>>>,
    // bytes written into the page and the like since they were last counted
    written: usize,
    // scenes that took too long, not yet held against the script
    slow: u32,
    // the events a script listens for: the others are never sent
    listens: std::collections::HashSet<String>,
    // code read from the web, kept for the import that asked for it
    modules: HashMap<String, String>,
    library: Library,
    // goes up when a menu or a button changed
    menus: u64,
    pictures: Vec<(String, Picture)>,
    canvases: HashMap<NodeId, Picture>,
    // the picture each canvas was drawn from, which stands for it wherever it is shown
    sources: HashMap<NodeId, String>,
    // and the filter it was drawn with
    filters: HashMap<NodeId, String>,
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
    // how often the script ran at all, and when it has to next, as of then
    runs: Cell<u64>,
    rest: Cell<Option<(u64, Option<f64>)>>,
    // when the user last clicked or pressed something of the script's
    used: Cell<Option<Instant>>,
    // how many nodes there may be before they are looked through
    roomy: Cell<usize>,
    start: Instant,
    styler: RefCell<Styler>,
    styled: RefCell<Option<Styled>>,
    css: String,
    // the css the script added, as last read
    added: RefCell<String>,
}

// `import(…)` is answered by the page's own function, which can wait for the web
fn withImports(source: &str) -> String {
    let mut whole = String::with_capacity(source.len() + 64);
    let mut rest = source;
    while let Some(at) = rest.find("import(") {
        let alone = !rest[..at].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.'));
        whole.push_str(&rest[..at]);
        whole.push_str(if alone { "__import(" } else { "import(" });
        rest = &rest[at + "import(".len()..];
    }
    whole.push_str(rest);
    return whole;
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
        if self.0.borrow().modules.contains_key(name) {
            return Ok(name.to_string());
        }
        self.0.borrow_mut().log.push(format!("blocked import of {name}"));
        return Err(rquickjs::Error::new_resolving(base, name));
    }
}

struct Sources(Rc<RefCell<Shared>>);

impl Loader for Sources {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        let kept = self.0.borrow().modules.get(name).cloned();
        return Module::declare(ctx.clone(), name, kept.unwrap_or_else(|| KAWARP.to_string()));
    }
}

impl Engine {
    pub fn new(theme: &Theme, scheme: Option<&str>, dark: bool, player: Player) -> Result<Self, String> {
        return Self::make(theme, scheme, dark, player, None);
    }

    // an engine of its own for each extension, so one that fails stops nothing else. `colors` are the theme's
    pub fn extension(extension: &Extension, colors: BTreeMap<String, Rgb>, dark: bool, player: Player, library: Library, fonts: Rc<dyn Fonts>) -> Result<Self, String> {
        let theme = Theme {
            name: extension.script.name.clone(),
            folder: std::path::PathBuf::new(),
            schemes: vec![Scheme { colors, ..Scheme::default() }],
            scripts: Vec::new(),
            css: String::new(),
            storage: extension.storage.clone(),
        };
        let engine = Self::make(&theme, None, dark, player, Some((library, fonts)))?;
        engine.shared.borrow_mut().scripts.push(extension.script.source.clone());
        let source = withImports(&extension.script.source);
        let run = if extension.isModule { engine.evaluateModule(&extension.script.name, &source) } else { engine.evaluate(&extension.script.name, &source, START_LIMIT) };
        engine.runJobs();
        return run.map(|()| engine);
    }

    fn make(theme: &Theme, scheme: Option<&str>, dark: bool, player: Player, extra: Option<(Library, Rc<dyn Fonts>)>) -> Result<Self, String> {
        let isExtension = extra.is_some();
        let (library, fonts) = extra.map(|(library, fonts)| (library, Some(fonts))).unwrap_or_default();
        let start = Instant::now();
        let deadline: Rc<Cell<Option<Instant>>> = Rc::default();
        let mut dom = Dom::parse(PAGE);
        dom.readsStyles = isExtension;
        let shared = Rc::new(RefCell::new(Shared {
            start,
            deadline: deadline.clone(),
            written: 0,
            slow: 0,
            painter: fonts.map(|fonts| Painter {
                fonts, styler: Styler::new(PAGE_CSS), css: String::new(), scene: Arc::default(), seen: None, structure: 0, moves: 0, places: HashMap::new(), scrolled: HashMap::new(),
                pictures: HashMap::new(), values: HashMap::new(), buttons: HashMap::new(), page: [0.0; 2],
            }),
            listens: Default::default(),
            modules: HashMap::new(),
            library,
            menus: 0,
            dom,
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
            filters: HashMap::new(),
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
        runtime.set_loader(Modules(shared.clone()), Sources(shared.clone()));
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
            context, runtime, shared, deadline, timeouts: Cell::new(0), runs: Cell::new(0), rest: Cell::new(None), used: Cell::new(None), roomy: Cell::new(MANY_NODES), start, styler, styled: RefCell::default(),
            css: theme.css.clone(), added: RefCell::default(),
        };
        engine.evaluate("dom.js", DOM, START_LIMIT)?;
        engine.evaluate("spicetify.js", SPICETIFY, START_LIMIT)?;
        for (name, source) in LIBRARIES.iter().filter(|_| isExtension) {
            engine.evaluate(name, source, START_LIMIT)?;
        }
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
        self.runs.set(self.runs.get() + 1);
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

    fn evaluateModule(&self, name: &str, source: &str) -> Result<(), String> {
        self.deadline.set(Some(Instant::now() + START_LIMIT));
        let result = self.context.with(|ctx| {
            let run = Module::evaluate(ctx.clone(), name, source).catch(&ctx).map_err(|error| format!("{name}: {error}"))?;
            // it may wait for something before it goes on, and what fails then is told like any other error
            let fast: Object = ctx.globals().get("__fast").map_err(|error| error.to_string())?;
            let report: Function = fast.get("report").map_err(|error| error.to_string())?;
            let catch: Function = run.get("catch").map_err(|error| error.to_string())?;
            return catch.call::<_, ()>((rquickjs::function::This(run.clone()), report)).map_err(|error| error.to_string());
        });
        self.deadline.set(None);
        return result;
    }

    fn call<T>(&self, name: &str, fill: impl for<'js> FnOnce(&Ctx<'js>, &mut Args<'js>) -> rquickjs::Result<()>, read: impl for<'js> FnOnce(rquickjs::Value<'js>) -> T) -> Option<T> {
        if self.isStopped() {
            return None;
        }
        self.runs.set(self.runs.get() + 1);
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
                self.runs.set(self.runs.get() + 1);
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
        self.tidy();
        // a script that did nothing since it was last asked has nothing new to say
        if let Some((_, due)) = self.rest.get().filter(|(runs, due)| *runs == self.runs.get() && due.is_none_or(|due| due > now)) {
            return due.map(|due| Duration::from_secs_f64((due - now) / 1000.0));
        }
        let wait = self.call(
            "tick",
            |_, args| { args.push_arg(now)?; args.push_arg(painting) },
            |value| value.as_number().unwrap_or(-1.0),
        );
        let runs = self.runs.get();
        self.runJobs();
        // one that did not get through its timers has the rest of them still to run
        let Some(wait) = wait else {
            self.rest.set(None);
            return (!self.isStopped()).then_some(Duration::from_millis(50));
        };
        let wait = Some(wait).filter(|wait| *wait >= 0.0);
        self.rest.set(Some((runs, wait.map(|wait| now + wait))));
        return wait.map(|wait| Duration::from_secs_f64(wait / 1000.0));
    }

    // now and then, what nobody can reach any more is let go; a script that has the app hold too much is stopped
    fn tidy(&self) {
        let (count, written) = {
            let shared = self.shared.borrow();
            (shared.dom.count(), shared.written)
        };
        if self.isStopped() || (count < self.roomy.get() && written < MAX_WRITTEN / 2) {
            return;
        }
        // the first round lets go of nodes only the page's own list keeps, the second finds which are gone
        for _ in 0..2 {
            self.call("sweep", |_, _| Ok(()), |_| ());
            self.runtime.run_gc();
        }
        let mut shared = self.shared.borrow_mut();
        shared.written = 0;
        let held = shared.held();
        self.roomy.set((shared.dom.count() * 2).max(MANY_NODES));
        if held > MAX_HELD {
            self.timeouts.set(MAX_TIMEOUTS);
            shared.log.push(format!("the script was stopped: it had the app hold {} MB", held >> 20));
        }
    }

    // whether its user just clicked or pressed something of the script's own
    pub fn wasUsed(&self) -> bool {
        return self.used.get().is_some_and(|at| at.elapsed() < GESTURE);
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
        if self.shared.borrow().painter.is_some() {
            let (queue, volume) = {
                let new = &self.shared.borrow().player;
                (old.queued != new.queued || old.next != new.next, old.volume != new.volume)
            };
            for (name, _) in [("queueChanged", queue), ("volumeChanged", volume)].into_iter().filter(|(_, changed)| *changed) {
                self.call(name, |_, _| Ok(()), |_| ());
            }
        }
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
        if !self.listens("onprogress") {
            return false;
        }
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
        self.used.set(Some(Instant::now()));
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

    fn screen(&self) -> Screen {
        let shared = self.shared.borrow();
        return Screen { width: shared.size[0], height: shared.size[1], dark: shared.dark };
    }

    // everything the extension draws itself; the same answer costs nothing until something changes
    pub fn scene(&self) -> Arc<Scene> {
        if self.isStopped() {
            // nothing of it would answer a click, not even what closes it
            return Arc::default();
        }
        let screen = self.screen();
        let mut shared = self.shared.borrow_mut();
        let scene = shared.scene(screen);
        let slow = std::mem::take(&mut shared.slow);
        if slow > 0 {
            self.timeouts.set(self.timeouts.get() + slow);
            shared.log.push("what the script draws took too long to work out".to_string());
        }
        return scene;
    }

    // where a part of the app is on screen, by the name its page gives it
    pub fn place(&self, selector: &str, rect: Rect) {
        let mut shared = self.shared.borrow_mut();
        let Some(id) = shared.select(selector).and_then(|selector| selector.query(&shared.dom, shared.dom.root(), false).first().copied()) else {
            return;
        };
        if let Some(painter) = &mut shared.painter {
            painter.moves += u64::from(painter.places.insert(id, rect) != Some(rect));
        }
    }

    // where the app drew one of its buttons
    pub fn placeButton(&self, node: NodeId, rect: Rect) {
        if let Some(painter) = &mut self.shared.borrow_mut().painter {
            painter.buttons.insert(node, rect);
        }
    }

    // everything of the app that can be clicked, for extensions that work with the keyboard. a click on one
    // comes back as the command `clickControl` with its place in the list
    pub fn setControls(&self, rects: &[Rect]) {
        let mut shared = self.shared.borrow_mut();
        let known = shared.select("[data-controls]").and_then(|selector| selector.query(&shared.dom, shared.dom.root(), false).first().copied());
        let holder = known.unwrap_or_else(|| {
            let holder = shared.dom.create("nav");
            shared.dom.setAttribute(holder, "data-controls", "");
            let page = shared.select("#main-view").and_then(|selector| selector.query(&shared.dom, shared.dom.root(), false).first().copied()).unwrap_or(1);
            shared.dom.insert(page, holder, 0);
            holder
        });
        let mut buttons: Vec<NodeId> = shared.dom.elementChildren(holder).collect();
        while buttons.len() < rects.len() {
            let button = shared.dom.create("button");
            shared.dom.setAttribute(button, "data-control", &buttons.len().to_string());
            shared.dom.insert(holder, button, 0);
            buttons.push(button);
        }
        if let Some(painter) = &mut shared.painter {
            for (i, button) in buttons.iter().enumerate() {
                painter.buttons.insert(*button, rects.get(i).copied().unwrap_or([0.0; 4]));
            }
        }
    }

    // how large a picture it shows is, once it is read
    pub fn pictureSize(&self, url: &str, size: [f32; 2]) {
        if let Some(painter) = &mut self.shared.borrow_mut().painter {
            painter.moves += u64::from(painter.pictures.insert(url.to_string(), size) != Some(size));
        }
    }

    pub fn setPageScroll(&self, at: f32, most: f32) {
        if let Some(painter) = &mut self.shared.borrow_mut().painter {
            painter.page = [at, most];
        }
    }

    pub fn setColors(&self, colors: BTreeMap<String, Rgb>) {
        let mut shared = self.shared.borrow_mut();
        if shared.scheme.colors != colors {
            shared.scheme.colors = colors;
            shared.looks += 1;
            shared.revision += 1;
        }
    }

    pub fn setLibrary(&self, library: Library) {
        self.shared.borrow_mut().library = library;
    }

    // the page the app shows, in the words of Spotify's own addresses, with its title
    pub fn setPage(&self, path: &str, title: &str) {
        {
            let mut shared = self.shared.borrow_mut();
            if shared.page == path {
                return;
            }
            shared.page = path.to_string();
            let heading = Selector::parse("[data-part=\"header-title\"]").and_then(|selector| selector.query(&shared.dom, shared.dom.root(), false).first().copied());
            if let Some(heading) = heading {
                shared.dom.setText(heading, title);
            }
        }
        self.call("pageChanged", |_, _| Ok(()), |_| ());
        self.runJobs();
    }

    // goes up when a menu or a button changed
    pub fn menus(&self) -> u64 {
        return self.shared.borrow().menus;
    }

    fn read<T: serde::de::DeserializeOwned + Default>(&self, name: &str, question: &str) -> T {
        let answer = self.call(name, |_, args| args.push_arg(question), |value| value.as_string().and_then(|text| text.to_string().ok())).flatten();
        self.runJobs();
        return answer.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    }

    pub fn profileMenu(&self) -> Vec<Entry> {
        return self.read("profileMenu", "");
    }

    pub fn buttons(&self) -> Vec<Button> {
        return self.read("buttons", "");
    }

    // what it adds to the menu of these songs, albums or the like
    pub fn contextMenu(&self, uris: &[String], context: Option<&str>) -> Vec<Entry> {
        return self.read("contextMenu", &json!({ "uris": uris, "context": context }).to_string());
    }

    pub fn clickMenu(&self, id: u32, uris: &[String], context: Option<&str>) {
        self.used.set(Some(Instant::now()));
        let question = json!({ "uris": uris, "context": context }).to_string();
        self.call("menuClick", |_, args| { args.push_arg(id)?; args.push_arg(question) }, |_| ());
        self.runJobs();
    }

    pub fn listens(&self, event: &str) -> bool {
        return self.shared.borrow().listens.contains(event);
    }

    // a key went down or up; answers whether the extension took it
    pub fn key(&self, down: bool, key: &str, [ctrl, shift, alt, meta]: [bool; 4], again: bool) -> bool {
        let target = {
            let shared = self.shared.borrow();
            if !["key", "keydown", "keyup", "keypress"].iter().any(|name| shared.listens.contains(*name)) && shared.painter.as_ref().is_none_or(|painter| painter.scene.isEmpty()) {
                return false;
            }
            shared.dom.focused.unwrap_or(0)
        };
        let init = json!({ "key": key, "code": key, "ctrlKey": ctrl, "shiftKey": shift, "altKey": alt, "metaKey": meta, "repeat": again }).to_string();
        let kind = if down { "keydown" } else { "keyup" };
        // what a shortcut does it does at once, so this counts before it is known to be one
        let used = self.used.replace(Some(Instant::now()));
        let took = self.call("key", |_, args| { args.push_arg(kind)?; args.push_arg(target)?; args.push_arg(init) }, |value| value.as_bool()).flatten().unwrap_or(false);
        self.runJobs();
        if !took {
            self.used.set(used);
        }
        return took;
    }

    // sends an event to a node; answers whether the script asked for nothing else to come of it
    fn send(&self, node: NodeId, kind: &str, init: &Value) -> bool {
        let init = init.to_string();
        let stopped = self.call("nodeEvent", |_, args| { args.push_arg(node)?; args.push_arg(kind)?; args.push_arg(init) }, |value| value.as_bool()).flatten().unwrap_or(false);
        self.runJobs();
        return stopped;
    }

    // what is under the pointer, of what the extension drew
    pub fn under(&self, at: [f32; 2]) -> Option<Hit> {
        let scene = self.scene();
        let fonts = self.shared.borrow().painter.as_ref()?.fonts.clone();
        return scene.at(at[0], at[1], &*fonts);
    }

    // the pointer moved or pressed something; answers whether the script took it from the app
    pub fn pointer(&self, pointer: Pointer) -> bool {
        let [x, y] = pointer.at;
        let hit = if pointer.onTop { self.under(pointer.at) } else { None };
        let (target, before, body) = {
            let mut shared = self.shared.borrow_mut();
            let body = shared.dom.elementChildren(shared.dom.root()).find(|id| shared.dom.node(*id).is_some_and(|node| node.tag == "body")).unwrap_or(0);
            // on something of the app that the page names, else on nothing in particular
            let part = shared.painter.as_ref().and_then(|painter| {
                let around = painter.places.iter().filter(|(_, rect)| layout::inside(**rect, x, y));
                return around.min_by(|a, b| (a.1[2] * a.1[3]).total_cmp(&(b.1[2] * b.1[3]))).map(|(id, _)| *id);
            });
            let target = hit.map(|hit| hit.node).or(part).unwrap_or(body);
            let before = shared.dom.hovered;
            let pressed = if pointer.pressed { hit.map(|hit| hit.node) } else if pointer.released { None } else { shared.dom.pressed };
            let now = hit.map(|hit| hit.node);
            if before != now || shared.dom.pressed != pressed {
                (shared.dom.hovered, shared.dom.pressed) = (now, pressed);
                let follows = shared.painter.as_ref().is_some_and(|painter| painter.styler.followsPointer());
                if follows && let Some(painter) = &mut shared.painter {
                    painter.styler.forget();
                    painter.moves += 1;
                }
            }
            (target, before, body)
        };
        let init = json!({
            "clientX": x, "clientY": y, "pageX": x, "pageY": y, "screenX": x, "screenY": y, "x": x, "y": y, "button": if pointer.asked { 2 } else { 0 }, "detail": if pointer.twice { 2 } else { 1 },
            "ctrlKey": pointer.ctrl, "shiftKey": pointer.shift, "altKey": pointer.alt, "metaKey": false, "pointerId": 1, "pointerType": "mouse",
        });
        let wants = |kind: &str| self.listens(kind);
        if pointer.moved {
            for kind in ["pointermove", "mousemove"].into_iter().filter(|kind| wants(kind)) {
                self.send(target, kind, &init);
            }
        }
        // also when something came under a pointer that stands still
        let now = hit.map(|hit| hit.node);
        if before != now {
            self.crossed(before, now, &init);
        }
        let mut taken = false;
        if hit.is_some() && (pointer.clicked || pointer.pressed) {
            self.used.set(Some(Instant::now()));
        }
        // a button that is switched off hears nothing
        if self.isOff(target) {
            return hit.is_some();
        }
        if pointer.pressed {
            for kind in ["pointerdown", "mousedown"].into_iter().filter(|kind| wants(kind)) {
                self.send(target, kind, &init);
            }
        }
        if pointer.released {
            for kind in ["pointerup", "mouseup"].into_iter().filter(|kind| wants(kind)) {
                self.send(target, kind, &init);
            }
        }
        if pointer.clicked {
            self.focus(hit.map(|hit| hit.node).filter(|node| *node != body));
            let refused = self.send(target, "click", &init);
            taken |= refused;
            if !refused {
                self.follow(target);
            }
            if pointer.twice && wants("dblclick") {
                self.send(target, "dblclick", &init);
            }
        }
        if pointer.asked && wants("contextmenu") {
            taken |= self.send(target, "contextmenu", &init);
        }
        return taken;
    }

    fn isOff(&self, node: NodeId) -> bool {
        let shared = self.shared.borrow();
        let mut current = Some(node);
        while let Some(node) = current.and_then(|id| shared.dom.node(id)) {
            if matches!(node.tag.as_str(), "button" | "input" | "select" | "textarea") {
                return node.attribute("disabled").is_some();
            }
            current = node.parent;
        }
        return false;
    }

    // the pointer left some nodes and came to others: those that hold both hear nothing
    fn crossed(&self, before: Option<NodeId>, now: Option<NodeId>, init: &Value) {
        let around = |node: Option<NodeId>| {
            let shared = self.shared.borrow();
            let mut nodes = Vec::new();
            let mut current = node;
            while let Some(id) = current {
                nodes.push(id);
                current = shared.dom.node(id).and_then(|node| node.parent);
            }
            return nodes;
        };
        let (left, came) = (around(before), around(now));
        let quiet = { let mut init = init.clone(); init["bubbles"] = json!(false); init };
        for (kind, over, nodes, others, first) in [("leave", "out", &left, &came, before), ("enter", "over", &came, &left, now)] {
            for pair in [format!("mouse{over}"), format!("pointer{over}")] {
                if let Some(node) = first.filter(|_| self.listens(&pair)) {
                    self.send(node, &pair, init);
                }
            }
            for name in [format!("mouse{kind}"), format!("pointer{kind}")] {
                if self.listens(&name) {
                    for node in nodes.iter().filter(|node| !others.contains(node)) {
                        self.send(*node, &name, &quiet);
                    }
                }
            }
        }
    }

    // a link leads somewhere unless the script took the click
    fn follow(&self, node: NodeId) {
        let shared = self.shared.borrow();
        let mut current = Some(node);
        while let Some(id) = current {
            let Some(node) = shared.dom.node(id) else {
                return;
            };
            if let Some(address) = node.attribute("href").filter(|_| node.tag == "a") {
                let address = address.to_string();
                drop(shared);
                self.shared.borrow_mut().goTo(&address);
                return;
            }
            current = node.parent;
        }
    }

    pub fn focus(&self, node: Option<NodeId>) {
        let before = std::mem::replace(&mut self.shared.borrow_mut().dom.focused, node);
        if before == node {
            return;
        }
        if let Some(painter) = &mut self.shared.borrow_mut().painter {
            painter.styler.forget();
            painter.moves += 1;
        }
        for (node, kinds) in [(before, ["blur", "focusout"]), (node, ["focus", "focusin"])] {
            for kind in kinds.into_iter().filter(|kind| self.listens(kind)) {
                if let Some(node) = node {
                    self.send(node, kind, &json!({ "bubbles": kind.starts_with("focus") && kind.len() > 5 }));
                }
            }
        }
    }

    // something was typed or chosen in a field: `done` once it is left or chosen for good
    pub fn input(&self, node: NodeId, value: &str, done: bool) {
        let known = {
            let mut shared = self.shared.borrow_mut();
            let kind = shared.dom.node(node).and_then(|field| field.attribute("type")).unwrap_or_default().to_string();
            if matches!(kind.as_str(), "checkbox" | "radio") {
                if value == "true" { shared.dom.setAttribute(node, "checked", "") } else { shared.dom.removeAttribute(node, "checked") }
                shared.looks += 1;
                shared.structure += 1;
                false
            } else {
                let painter = shared.painter.as_mut();
                painter.is_some_and(|painter| {
                    painter.moves += 1;
                    painter.values.insert(node, value.to_string()).as_deref() == Some(value)
                })
            }
        };
        if !known {
            self.send(node, "input", &json!({}));
        }
        if done {
            self.send(node, "change", &json!({}));
        }
    }

    // the wheel turned over something that scrolls; answers whether it did
    pub fn wheel(&self, at: [f32; 2], delta: [f32; 2]) -> bool {
        let Some(scroll) = self.scene().scrollAt(at[0], at[1]) else {
            return false;
        };
        let moved = [(scroll.at[0] - delta[0]).clamp(0.0, scroll.most[0]), (scroll.at[1] - delta[1]).clamp(0.0, scroll.most[1])];
        self.scrollTo(scroll.node, moved);
        return true;
    }

    pub fn scrollTo(&self, node: NodeId, to: [f32; 2]) {
        if let Some(painter) = &mut self.shared.borrow_mut().painter {
            painter.moves += u64::from(painter.scrolled.insert(node, to) != Some(to));
        }
        if self.listens("scroll") {
            self.send(node, "scroll", &json!({ "bubbles": false }));
        }
    }

    // the words to show beside the pointer, from the nearest node that has some
    pub fn hint(&self) -> Option<String> {
        let shared = self.shared.borrow();
        let mut current = shared.dom.hovered;
        while let Some(id) = current {
            let node = shared.dom.node(id)?;
            let words = ["data-tip", "title"].iter().find_map(|name| node.attribute(name)).filter(|words| !words.is_empty());
            if let Some(words) = words {
                return Some(words.to_string());
            }
            current = node.parent;
        }
        return None;
    }

    // a node's own tag, for looking into what a script made
    pub fn describe(&self, node: NodeId) -> String {
        return self.shared.borrow().dom.outerHtml(node).chars().take(120).collect::<String>().replace('\n', " ");
    }

    // a file the extension asks for from the web may only come from a server its own code names
    pub fn names(&self, host: &str) -> bool {
        let shared = self.shared.borrow();
        return shared.scripts.iter().chain(shared.modules.values()).any(|script| script.contains(host));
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

    // everything the script keeps for its next run
    pub fn storage(&self) -> BTreeMap<String, String> {
        return self.shared.borrow().storage.clone();
    }

    // the same, when that changed
    pub fn takeStorage(&self) -> Option<BTreeMap<String, String>> {
        let mut shared = self.shared.borrow_mut();
        return std::mem::take(&mut shared.stored).then(|| shared.storage.clone());
    }

    pub fn takeLog(&self) -> Vec<String> {
        let mut log = std::mem::take(&mut self.shared.borrow_mut().log);
        log.truncate(MAX_LOG);
        return log;
    }

    // how many nodes the page has, with those only scripts still hold
    pub fn nodes(&self) -> usize {
        return self.shared.borrow().dom.count();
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

    fn scene(&mut self, screen: Screen) -> Arc<Scene> {
        let Some(mut painter) = self.painter.take() else {
            return Arc::default();
        };
        let now = (self.looks, self.structure, screen, painter.moves);
        if painter.seen != Some(now) {
            if painter.structure != self.structure {
                painter.structure = self.structure;
                let css = self.dom.styleSheets();
                if css != painter.css {
                    painter.styler = Styler::new(&format!("{PAGE_CSS}\n{css}"));
                    painter.css = css;
                }
                painter.styler.forget();
            }
            let limit = Instant::now() + CALL_LIMIT;
            let canvases = |id: NodeId| self.sources.get(&id).map(|url| (url.clone(), self.filters.get(&id).and_then(|filter| crate::style::filterOf(filter))));
            let stage = Stage {
                dom: &self.dom, screen, fonts: &*painter.fonts, places: &painter.places, scrolled: &painter.scrolled, pictures: &painter.pictures, canvases: &canvases, values: &painter.values, limit,
            };
            let scene = layout::scene(&stage, &mut painter.styler, &|name| self.computed(self.dom.root(), name));
            // one that takes too long is left as it was, and held against the script
            self.slow += u32::from(scene.is_none() || Instant::now() > limit);
            if let Some(scene) = scene {
                painter.scene = Arc::new(scene);
            }
            painter.seen = Some(now);
        }
        let scene = painter.scene.clone();
        self.painter = Some(painter);
        return scene;
    }

    // how many bytes the app holds for the script
    fn held(&self) -> usize {
        let pairs = |values: &HashMap<NodeId, String>| values.values().map(|value| value.len() + 64).sum::<usize>();
        let modules: usize = self.modules.values().chain(&self.scripts).map(String::len).sum();
        return self.dom.weight() + modules + self.painter.as_ref().map(|painter| pairs(&painter.values)).unwrap_or(0) + pairs(&self.filters) + pairs(&self.sources);
    }

    // where a node is on screen: drawn by the extension, or by the app under the page's name for it
    fn rect(&mut self, id: NodeId) -> Rect {
        let screen = Screen { width: self.size[0], height: self.size[1], dark: self.dark };
        let scene = self.scene(screen);
        let Some(painter) = &self.painter else {
            return [0.0; 4];
        };
        if id == self.dom.root() || self.dom.node(id).is_some_and(|node| node.tag == "body") {
            return [0.0, 0.0, screen.width, screen.height];
        }
        let known = |id: NodeId| scene.rects.get(&id).or_else(|| painter.places.get(&id)).or_else(|| painter.buttons.get(&id)).copied();
        // a box around one of its buttons is where the button is
        return known(id).or_else(|| self.dom.elementChildren(id).find_map(known)).unwrap_or([0.0; 4]);
    }

    // whether a node is the app's own page, the part that scrolls
    fn isPage(&self, id: NodeId) -> bool {
        return self.painter.is_some() && self.dom.node(id).is_some_and(|node| node.classes.iter().any(|class| class.contains("scroll-node") || class == "os-viewport"));
    }

    fn goTo(&mut self, address: &str) {
        if address.starts_with("https://") || address.starts_with("http://") {
            self.requests.push(Request::OpenWeb(address.to_string()));
        } else if !address.is_empty() && !address.starts_with('#') && !address.starts_with("javascript:") {
            self.requests.push(Request::OpenPage(address.to_string()));
        }
    }

    // the value a field shows
    fn value(&self, id: NodeId) -> Option<String> {
        let typed = self.painter.as_ref().and_then(|painter| painter.values.get(&id));
        let node = self.dom.node(id)?;
        return match node.tag.as_str() {
            "select" => {
                let options = layout::optionsOf(&self.dom, id);
                options.get(layout::chosenOption(&self.dom, id, typed.map(String::as_str))).map(|option| layout::optionValue(&self.dom, *option))
            }
            "option" => Some(layout::optionValue(&self.dom, id)),
            "textarea" => typed.cloned().or_else(|| Some(self.dom.textOf(id))),
            _ => typed.cloned().or_else(|| node.attribute("value").map(str::to_string)),
        };
    }

    fn playerState(&self) -> Value {
        let player = &self.player;
        let mut item = json!({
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
        let mut data = json!({});
        if self.painter.is_some() {
            item["uid"] = json!("");
            item["provider"] = json!("context");
            item["mediaType"] = json!("audio");
            item["duration"] = json!({ "milliseconds": player.duration });
            item["artists"] = player.artists.iter().map(|(name, uri)| json!({ "name": name, "uri": uri })).collect();
            item["album"] = json!({ "name": player.album, "uri": player.albumUri, "images": [{ "url": player.cover }] });
            item["images"] = json!([{ "url": player.cover, "label": "standard" }]);
            let metadata = &mut item["metadata"];
            for (i, (name, uri)) in player.artists.iter().enumerate() {
                let more = if i == 0 { String::new() } else { format!(":{i}") };
                metadata[format!("artist_name{more}")] = json!(name);
                metadata[format!("artist_uri{more}")] = json!(uri);
            }
            let kind = if player.isEpisode { "episode" } else { "track" };
            for (name, value) in [
                ("duration", player.duration.to_string()),
                ("is_explicit", player.explicit.to_string()),
                ("is_advertisement", "false".to_string()),
                ("media.type", "audio".to_string()),
                ("media.manifest_id", String::new()),
                ("collection.in_collection", player.heart.to_string()),
                ("collection.can_add", "true".to_string()),
                ("context_uri", player.contextUri.clone()),
                ("entity_uri", player.contextUri.clone()),
                ("type", kind.to_string()),
            ] {
                metadata[name] = json!(value);
            }
            data["context"] = json!({ "uri": player.contextUri, "url": format!("context://{}", player.contextUri), "metadata": { "context_description": player.contextName, "title": player.contextName } });
            data["context_uri"] = json!(player.contextUri);
        }
        data["item"] = item;
        return json!({
            // nothing playing is no item at all, as in Spotify
            "data": if player.uri.is_empty() { Value::Null } else { data },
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
        if self.painter.is_some() {
            // counted for every order, since each may leave something behind
            self.written += args.iter().filter_map(Value::as_str).map(str::len).sum::<usize>() + 64 * usize::from(op.starts_with("node.create"));
            let writes = op.starts_with("node.create") || op.starts_with("node.set") || matches!(op, "node.insert" | "style.set" | "module.keep");
            if (writes && self.written > MAX_WRITTEN) || self.requests.len() > MAX_REQUESTS {
                return if op.starts_with("node.create") { Some(json!(self.dom.root()).to_string()) } else { None };
            }
        }
        let reply = match op {
            "clock" => json!(self.start.elapsed().as_secs_f64() * 1000.0),
            // the top of each node's tree, or 0 for those in the page
            "node.tops" => {
                let tops = args.first().and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(|id| {
                    let mut top = id as NodeId;
                    while let Some(parent) = self.dom.node(top).and_then(|node| node.parent) {
                        top = parent;
                    }
                    return if top == self.dom.root() { 0 } else { top };
                });
                json!(tops.collect::<Vec<_>>())
            }
            "node.sweep" => {
                let held: Vec<NodeId> = args.first().and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64).map(|id| id as NodeId).collect();
                for id in self.dom.sweep(&held) {
                    self.canvases.remove(&id);
                    self.sources.remove(&id);
                    self.filters.remove(&id);
                    if let Some(painter) = &mut self.painter {
                        painter.values.remove(&id);
                        painter.scrolled.remove(&id);
                        painter.buttons.remove(&id);
                    }
                    for place in [&mut self.dom.hovered, &mut self.dom.pressed, &mut self.dom.focused] {
                        *place = place.filter(|known| *known != id);
                    }
                }
                // styles are kept by node, and another node may take its place
                self.structure += 1;
                self.looks += 1;
                return None;
            }
            // a node and everything in it
            "node.inside" => {
                let mut inside = Vec::new();
                let mut pending = vec![id];
                while let Some(id) = pending.pop() {
                    inside.push(id);
                    pending.extend(self.dom.node(id).map(|node| node.children.as_slice()).unwrap_or_default());
                }
                json!(inside)
            }
            "style.text" => json!(self.dom.styleText(id)),
            "node.active" => json!(self.dom.focused.unwrap_or(0)),
            "node.root" => json!(self.dom.root()),
            "node.tag" => json!(self.dom.node(id).map(|node| if node.isElement() { node.tag.as_str() } else { "#text" }).unwrap_or_default()),
            "node.create" => json!(self.dom.create(text(0))),
            "node.createText" => json!(self.dom.createText(text(0))),
            "node.query" => {
                let root = if id == 0 { self.dom.root() } else { id };
                let all = args.get(2).and_then(Value::as_bool).unwrap_or(false);
                json!(self.select(text(1)).map(|selector| selector.queryUntil(&self.dom, root, all, self.deadline.get())).unwrap_or_default())
            }
            "node.matches" => json!(self.select(text(1)).is_some_and(|selector| selector.matches(&self.dom, id, None))),
            "node.children" => json!(self.dom.elementChildren(id).collect::<Vec<_>>()),
            "node.parent" => json!(self.dom.node(id).and_then(|node| node.parent).unwrap_or(0)),
            "node.text" => json!(self.dom.textOf(id)),
            "node.html" => json!(self.dom.html(id)),
            "node.attr" if text(1).eq_ignore_ascii_case("style") && self.dom.readsStyles => json!(self.dom.node(id).filter(|node| !node.style.is_empty()).map(|_| self.dom.styleText(id))?),
            "node.attr" => json!(self.dom.node(id)?.attribute(text(1))?),
            "node.added" => json!(self.dom.isAdded(id)),
            "node.childNodes" => json!(self.dom.node(id).map(|node| node.children.clone()).unwrap_or_default()),
            "node.outerHtml" => json!(self.dom.outerHtml(id)),
            "node.attrNames" => {
                let mut names = self.dom.node(id).map(|node| node.attributes.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>()).unwrap_or_default();
                if self.dom.readsStyles && self.dom.node(id).is_some_and(|node| !node.style.is_empty()) {
                    names.push("style".to_string());
                }
                json!(names)
            }
            "window.hidden" => json!(!self.visible),
            "storage.clear" => {
                self.storage.clear();
                self.stored = true;
                return None;
            }
            "node.rect" => json!(self.rect(id)),
            "listen" => {
                self.listens.insert(text(0).to_string());
                return None;
            }
            // how far a node is scrolled, and how much further it could be
            "node.scroll" if self.isPage(id) => {
                let [at, most] = self.painter.as_ref().map(|painter| painter.page).unwrap_or_default();
                json!([0.0, at, 0.0, most])
            }
            "node.scroll" => {
                let screen = Screen { width: self.size[0], height: self.size[1], dark: self.dark };
                let scene = self.scene(screen);
                json!(scene.scrolls.iter().find(|scroll| scroll.node == id).map(|scroll| [scroll.at[0], scroll.at[1], scroll.most[0], scroll.most[1]]).unwrap_or([0.0; 4]))
            }
            "node.scrollTo" => {
                let to = [1, 2].map(|i| args.get(i).and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as f32);
                if self.isPage(id) {
                    // the app moves it, and several steps may come before it does
                    let painter = self.painter.as_mut()?;
                    let to = to[1].min(painter.page[1]);
                    if painter.page[0] == to {
                        return None;
                    }
                    painter.page[0] = to;
                    self.requests.push(Request::Command { name: "pageScroll".to_string(), args: vec![json!(to)] });
                } else if let Some(painter) = &mut self.painter {
                    painter.moves += u64::from(painter.scrolled.insert(id, to) != Some(to));
                    self.revision += 1;
                }
                return None;
            }
            "node.reveal" => return None,
            "node.focus" => {
                self.dom.focused = Some(id).filter(|id| *id != 0);
                self.revision += 1;
                if let Some(painter) = &mut self.painter {
                    painter.styler.forget();
                    painter.moves += 1;
                }
                return None;
            }
            "node.value" => json!(self.value(id)?),
            "node.setValue" => {
                let value = text(1).to_string();
                if let Some(painter) = &mut self.painter {
                    painter.moves += 1;
                    painter.values.insert(id, value);
                }
                self.revision += 1;
                return None;
            }
            // a click made by a script, on one of the app's own controls or on a link
            "node.clicked" => {
                let control = self.dom.node(id).and_then(|node| node.attribute("data-control")).and_then(|index| index.parse::<u32>().ok());
                if let Some(index) = control {
                    self.requests.push(Request::Command { name: "clickControl".to_string(), args: vec![json!(index)] });
                }
                let part = self.dom.node(id).filter(|_| !self.dom.isAdded(id)).and_then(|node| node.attribute("data-part")).map(str::to_string);
                if let Some(part) = part {
                    self.requests.push(Request::Command { name: "clickPart".to_string(), args: vec![json!(part)] });
                }
                let address = self.dom.node(id).filter(|node| node.tag == "a").and_then(|node| node.attribute("href")).map(str::to_string);
                if let Some(address) = address {
                    self.goTo(&address);
                }
                return None;
            }
            "style.clear" => {
                for (name, _) in self.dom.node(id).map(|node| node.style.clone()).unwrap_or_default() {
                    self.dom.setStyle(id, &name, None);
                }
                self.revision += 1;
                self.looks += 1;
                return None;
            }
            "ui.changed" => {
                self.menus += 1;
                self.revision += 1;
                return None;
            }
            "module.keep" => {
                self.modules.insert(text(0).to_string(), withImports(text(1)));
                return None;
            }
            "player.queue" => {
                let songs = |songs: &[Song], provider: &str| songs.iter().enumerate().map(|(i, song)| json!({
                    "uri": song.uri, "uid": format!("{provider}-{i}"), "name": song.title, "type": "track", "provider": provider, "duration": { "milliseconds": song.duration },
                    "metadata": {
                        "title": song.title, "artist_name": song.artist, "album_title": song.album, "image_url": song.cover, "image_xlarge_url": song.cover, "duration": song.duration.to_string(),
                        "is_queued": (provider == "queue").to_string(),
                    },
                })).collect::<Vec<_>>();
                json!({ "queued": songs(&self.player.queued, "queue"), "next": songs(&self.player.next, "context") })
            }
            "library.playlists" => if self.library.playlists.is_array() { self.library.playlists.clone() } else { json!([]) },
            "library.local" => json!(self.library.local.iter().map(|uri| json!({ "uri": uri })).collect::<Vec<_>>()),
            "account.user" => self.library.user.clone(),
            "app.locale" => json!(if self.library.locale.is_empty() { "en" } else { &self.library.locale }),
            "library.contains" => {
                let uris = args.get(1).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
                self.requests.push(Request::Saved { id, uris });
                return None;
            }
            "spotify.get" => {
                self.requests.push(Request::Spotify { id, path: text(1).to_string() });
                return None;
            }
            "web.fetch" | "web.script" => {
                let headers = args.get(3).and_then(Value::as_object).into_iter().flatten().filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string()))).collect();
                let body = args.get(4).and_then(Value::as_str).map(str::to_string);
                let method = if text(2).is_empty() { "GET" } else { text(2) }.to_string();
                self.requests.push(Request::Web { id, url: text(1).to_string(), method, headers, body, isScript: op == "web.script" });
                return None;
            }
            "clipboard.copy" => {
                self.requests.push(Request::Copy(text(0).to_string()));
                return None;
            }
            "page.web" => {
                self.goTo(text(0));
                return None;
            }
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
                        if let Some(painter) = &mut self.painter {
                            painter.moves += 1;
                        }
                        return None;
                    }
                }
                if op == "node.setAttr" && self.dom.node(id).is_some_and(|node| node.attribute(text(1)) == Some(text(2))) {
                    return None;
                }
                let whole = self.painter.is_some() && self.dom.node(id).is_some_and(|node| matches!(node.tag.as_str(), "html" | "body" | "head"));
                match op {
                    // writing the page anew would put the app's own parts among what the extension made: only
                    // what comes after them is taken
                    "node.setText" if whole => return None,
                    "node.setHtml" if whole => {
                        let old = self.dom.html(id);
                        let Some(more) = text(1).strip_prefix(old.as_str()).filter(|more| !more.is_empty()) else {
                            return None;
                        };
                        let holder = self.dom.create("div");
                        self.dom.setHtml(holder, more);
                        for child in self.dom.node(holder).map(|node| node.children.clone()).unwrap_or_default() {
                            self.dom.insert(id, child, 0);
                        }
                    }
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
                    if self.painter.is_some() || !matches!(text(1), "left" | "top" | "right" | "bottom") {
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
                if self.log.len() >= MAX_LOG {
                    return None;
                }
                // where it happened, as far as the script's own lines say
                let place = text(2).lines().take(3).map(str::trim).collect::<Vec<_>>().join(" ");
                self.log.push(format!("{}: {}{}{place}", text(0), text(1).chars().take(2000).collect::<String>(), if place.is_empty() { "" } else { " " }));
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
                if self.painter.is_some() && (self.sources.get(&id).map(String::as_str) != Some(text(3)) || self.filters.get(&id).map(String::as_str) != Some(text(8))) {
                    self.sources.insert(id, text(3).to_string());
                    self.filters.insert(id, text(8).to_string());
                    self.revision += 1;
                    self.looks += 1;
                }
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
