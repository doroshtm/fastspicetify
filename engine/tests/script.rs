#![allow(non_snake_case, clippy::needless_return)]

use std::path::PathBuf;
use std::time::Instant;

use fastspicetify::theme::Script;
use fastspicetify::{Engine, Player, Theme};

fn run(source: &str) -> Engine {
    let theme = Theme {
        name: "test".into(),
        folder: PathBuf::new(),
        schemes: Vec::new(),
        scripts: vec![Script { name: "theme.js".into(), source: source.into() }],
        css: String::new(),
        storage: Default::default(),
    };
    return Engine::new(&theme, None, true, Player::default()).unwrap();
}

#[test]
fn scriptsWriteColorsOverTheScheme() {
    let engine = run("document.documentElement.style.setProperty('--spice-main', '#102030');");
    assert_eq!(engine.colors()["main"], [0x10, 0x20, 0x30]);
    assert_eq!(engine.colors()["button"], [0x1d, 0xb9, 0x54]);
}

#[test]
fn writingTheSameColorAgainChangesNothing() {
    let engine = run("setInterval(() => document.documentElement.style.setProperty('--spice-main', '#102030'), 4);");
    std::thread::sleep(std::time::Duration::from_millis(10));
    engine.tick(true);
    let revision = engine.revision();
    std::thread::sleep(std::time::Duration::from_millis(10));
    engine.tick(true);
    assert_eq!(engine.revision(), revision);
}

#[test]
fn anEndlessScriptIsStoppedAndTheAppGoesOn() {
    let start = Instant::now();
    let engine = run("while(true) {}");
    assert!(start.elapsed().as_secs() < 5);
    assert!(engine.takeLog().iter().any(|line| line.contains("interrupted")));

    let engine = run("setInterval(() => { while(true) {} }, 4);");
    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        engine.tick(true);
    }
    assert!(engine.isStopped());
    assert_eq!(engine.colors()["button"], [0x1d, 0xb9, 0x54]);
}

#[test]
fn anEndlessPromiseChainIsStopped() {
    let start = Instant::now();
    let engine = run("const again = () => Promise.resolve().then(again); again();");
    assert!(start.elapsed().as_secs() < 5);
    assert_eq!(engine.tick(true), None);
}

#[test]
fn scriptsCannotTakeAllTheMemory() {
    let engine = run("const all = []; while(true) { all.push(new Array(100000).fill(1.5)); }");
    assert!(engine.memory() < 80 << 20);
}

#[test]
fn sheetsAScriptAddsAreUsed() {
    let engine = run(
        "const style = document.createElement('style');
        style.textContent = '.main-card-card { background: #112233 }';
        document.head.appendChild(style);
        setTimeout(() => { style.textContent = '.main-card-card { background: #445566 }'; }, 0);",
    );
    let card = |engine: &Engine| engine.styles().part("card").unwrap().normal.background;
    assert_eq!(card(&engine), Some([0x11, 0x22, 0x33, 255]));
    std::thread::sleep(std::time::Duration::from_millis(5));
    engine.tick(true);
    assert_eq!(card(&engine), Some([0x44, 0x55, 0x66, 255]));
}

#[test]
fn thePageBehavesLikeOne() {
    let engine = run(
        "const out = [];
        const box = document.createElement('div');
        box.innerHTML = '<b>one</b>';
        document.body.append(box);
        const fragment = document.createDocumentFragment();
        fragment.append(document.createElement('i'), 'text');
        box.append(fragment);
        box.insertAdjacentHTML('beforeend', '<u>two</u>');
        box.firstElementChild.after(document.createElement('s'));
        out.push(box.innerHTML, box.cloneNode(true).outerHTML.length > 0, box.lastElementChild.localName);
        new ResizeObserver((entries) => out.push(entries.length)).observe(box);
        out.push(new URL('https://a.b/c?d=e').searchParams.get('d'), navigator.userAgent.includes('Spotify'));
        const canvas = document.createElement('canvas').getContext('2d');
        canvas.beginPath();
        canvas.fillStyle = 'red';
        new Spicetify.Topbar.Button('Mine', '<svg></svg>', () => box.setAttribute('clicked', 'yes'));
        Spicetify.ReactDOM.render(Spicetify.React.createElement('div', null, 'x'), box);
        setTimeout(() => { box.id = out.join('|'); }, 0);",
    );
    std::thread::sleep(std::time::Duration::from_millis(5));
    engine.tick(true);
    let log = engine.takeLog();
    assert!(log.is_empty(), "{log:?}");
    assert!(engine.click("[aria-label=Mine]"));
    let expected = "<b>one</b><s></s><i></i>text<u>two</u>|true|u|e|true|1";
    let found = format!("[id=\"{expected}\"][clicked=yes]");
    assert!(engine.click(&found), "{:?}", engine.takeLog());
}

#[test]
fn scriptsReadTheCoversPixels() {
    let engine = run(
        "const image = new Image();
        image.onload = () => {
            const canvas = document.createElement('canvas');
            canvas.width = canvas.height = 2;
            const pen = canvas.getContext('2d');
            pen.drawImage(image, 0, 0, 2, 2);
            document.body.id = [image.naturalWidth, ...pen.getImageData(1, 0, 1, 1).data].join('-');
        };
        image.onerror = () => { document.body.id = 'none'; };
        image.src = 'cover';",
    );
    let [fastspicetify::Request::Picture { id, url }] = &engine.takeRequests()[..] else {
        panic!("no picture was asked for");
    };
    let picture = fastspicetify::Picture { width: 2, height: 1, rgba: vec![1, 2, 3, 255, 9, 8, 7, 255] };
    engine.settlePicture(*id, url, Some(picture));
    assert!(engine.click("[id=\"2-9-8-7-255\"]"), "{:?}", engine.takeLog());
}

#[test]
fn scriptsKeepTheirSettings() {
    let engine = run("localStorage.setItem('mode', 'dark'); localStorage.setItem('gone', 1); localStorage.removeItem('gone');");
    let kept = engine.takeStorage().unwrap();
    assert_eq!(kept.into_iter().collect::<Vec<_>>(), [("mode".to_string(), "dark".to_string())]);
    engine.eval("localStorage.setItem('mode', 'dark')");
    assert_eq!(engine.takeStorage(), None, "the same value is no change");
}

#[test]
fn scriptsGetNoTokenNetworkOrModules() {
    let engine = run(
        "document.body.id = Spicetify.Platform.AuthorizationAPI.getState().token.accessToken;
        fetch('https://example.com').catch((error) => document.body.setAttribute('fetch', error.message));
        import('https://example.com/x.js').catch(() => document.body.setAttribute('import', 'blocked'));",
    );
    engine.tick(true);
    assert!(engine.click("body[id=\"fastspicetify\"][fetch*=\"not available\"][import=\"blocked\"]"), "{:?}", engine.takeLog());
}

#[test]
fn aClockAThemeKeepsCostsNoStyling() {
    let engine = run("window.clock = document.createElement('div'); clock.className = 'clock'; document.body.append(clock); clock.innerText = '0:01';");
    let before = engine.styles();
    engine.eval("clock.innerText = '0:02'; clock.style.left = '12px'; clock.className = 'clock';");
    assert!(std::sync::Arc::ptr_eq(&before, &engine.styles()));
    engine.eval("clock.style.color = 'red'");
    assert!(!std::sync::Arc::ptr_eq(&before, &engine.styles()));
}

#[test]
fn aLayerIsReplacedOnceItsFadeEnds() {
    let engine = run(
        "const box = document.createElement('div'); document.body.append(box);
        window.show = (name) => {
            const layer = document.createElement('div'); layer.className = 'layer-bg'; layer.style.backgroundImage = `url(https://x/${name}.png)`;
            layer.addEventListener('animationend', (event) => { while(event.target === layer && box.firstChild !== layer) box.firstChild.remove(); });
            box.append(layer);
        };
        show('a'); show('b');",
    );
    let picture = || engine.styles().part(".layer-bg").and_then(|part| part.normal.image.clone());
    let newest = Some(fastspicetify::style::Image::Url("https://x/b.png".into()));
    assert_eq!(picture(), newest);
    std::thread::sleep(std::time::Duration::from_millis(850));
    engine.tick(true);
    assert_eq!(picture(), newest);
    engine.eval("document.body.id = document.querySelectorAll('.layer-bg').length === 1 ? 'one' : 'more'");
    assert!(engine.click("body[id=one]"), "{:?}", engine.takeLog());
}
