// the Spicetify global theme scripts expect, answered by the app instead of Spotify's client
(() => {
    const { host, hostAsync, EventTarget, Event } = globalThis.__fast;
    const events = new EventTarget();
    const state = () => host('player.state');

    const formatTime = (time) => {
        const seconds = Math.floor(time / 1000);
        return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
    };

    const Player = {
        origin: { _state: {} },
        get data() { return state().data; },
        addEventListener: (type, callback) => events.addEventListener(type, callback),
        removeEventListener: (type, callback) => events.removeEventListener(type, callback),
        dispatchEvent: (event) => events.dispatchEvent(event),
        getProgress: () => state().progress,
        getDuration: () => state().duration,
        getProgressPercent: () => state().duration ? state().progress / state().duration : 0,
        getVolume: () => state().volume,
        getShuffle: () => state().shuffle,
        getRepeat: () => state().repeat,
        getHeart: () => state().heart,
        getMute: () => state().volume === 0,
        isPlaying: () => state().playing,
        formatTime
    };
    for(const name of ['play', 'pause', 'next', 'back', 'togglePlay', 'toggleShuffle', 'toggleRepeat', 'toggleHeart',
        'seek', 'setVolume', 'setShuffle', 'setRepeat', 'playUri']) {
        Player[name] = (...args) => host('player.command', name, ...args);
    }

    class URI {
        constructor(type, id) {
            this.type = type;
            this.id = id;
        }

        static from(value) {
            const parts = String(value).replace(/^https:\/\/open\.spotify\.com\//, 'spotify:').split(/[:/?]/);
            return parts[0] === 'spotify' && parts[2] ? new URI(parts[1], parts[2]) : null;
        }

        static fromString(value) {
            return URI.from(value);
        }

        toURI() {
            return 'spotify:' + this.type + ':' + this.id;
        }

        toString() {
            return this.toURI();
        }
    }
    for(const type of ['Track', 'Album', 'Artist', 'Playlist', 'Show', 'Episode', 'Folder']) {
        URI['is' + type] = (value) => URI.from(value)?.type === type.toLowerCase();
    }

    let nextItem = 1;
    const items = new Map();
    class MenuItem {
        constructor(name, onClick, shouldAdd = () => true, icon = '', disabled = false) {
            Object.assign(this, { name, onClick, shouldAdd, icon, disabled, id: nextItem++ });
        }

        register() {
            items.set(this.id, this);
            host('menu.add', this.id, this.name, this.icon);
        }

        setState(state) { this.isEnabled = state; }
        setName(name) { this.name = name; }
        setIcon(icon) { this.icon = icon; }
        addItem() {}
        removeItem() {}

        deregister() {
            items.delete(this.id);
            host('menu.remove', this.id);
        }
    }

    // settings windows and buttons themes add through React are accepted; the app does not show them
    const React = {
        Fragment: 'fragment',
        createElement: (type, props, ...children) => ({ type, props: { ...props, children } }),
        cloneElement: (element, props) => ({ ...element, props: { ...element.props, ...props } }),
        useState: (first) => [typeof first === 'function' ? first() : first, () => {}],
        useReducer: (reduce, first) => [first, () => {}],
        useRef: (current = null) => ({ current }),
        useMemo: (make) => make(),
        useCallback: (callback) => callback,
        useEffect() {},
        useLayoutEffect() {},
        useContext: () => ({}),
        useSyncExternalStore: (subscribe, read) => read(),
        createContext: (value) => ({ Provider: 'fragment', Consumer: 'fragment', value }),
        createRef: () => ({ current: null }),
        memo: (component) => component,
        forwardRef: (component) => component,
        lazy: () => 'fragment',
        Children: { toArray: (children) => [children].flat(), map: (children, callback) => [children].flat().map(callback) },
        Component: class {
            constructor(props) {
                this.props = props;
                this.state = {};
            }

            setState(next) {
                Object.assign(this.state, next);
            }
        }
    };
    React.PureComponent = React.Component;
    const root = { render() {}, unmount() {} };
    const ReactDOM = { render() {}, createRoot: () => root, unmountComponentAtNode: () => true, createPortal: (child) => child, flushSync: (callback) => callback() };

    const listener = { addListener() {}, removeListener() {}, on() {}, off() {} };
    const quiet = (known) => new Proxy(known, {
        get: (target, name) => name in target || typeof name === 'symbol' || name === 'then' ? target[name] : async () => null
    });

    // a button of the top bar or player bar, which scripts then find in the page like any other
    const buttonIn = (selector) => class {
        constructor(label, icon, onClick, disabled = false) {
            this.element = document.createElement('button');
            this.element.className = 'main-topBar-button main-actionButtons-button';
            this.element.setAttribute('aria-label', label);
            this.element.innerHTML = String(icon ?? '').startsWith('<') ? icon : '';
            this.element.onclick = () => onClick?.(this);
            Object.assign(this, { label, icon, onClick, disabled });
            document.querySelector(selector)?.append(this.element);
        }

        register() {}
        deregister() { this.element.remove(); }
    };

    globalThis.Spicetify = {
        React,
        ReactDOM,
        ReactJSX: { jsx: React.createElement, jsxs: React.createElement, Fragment: 'fragment' },
        ReactComponent: new Proxy({}, { get: () => 'fragment' }),
        SVGIcons: new Proxy({}, { get: () => '' }),
        Topbar: { Button: buttonIn('.main-actionButtons'), leftGeneratedClassName: '', rightGeneratedClassName: '' },
        Playbar: { Button: buttonIn('.main-nowPlayingBar-extraControls'), Widget: buttonIn('.main-nowPlayingWidget-nowPlaying') },
        PopupModal: { display() {}, hide() {}, addEventListener() {} },
        Keyboard: { KEYS: {}, registerShortcut() {}, registerIsolatedShortcut() {}, registerImportantShortcut() {}, _deregisterShortcut() {}, deregisterImportantShortcut() {}, changeShortcut() {} },
        Mousetrap: Object.assign(function() { return { bind() {}, unbind() {} }; }, { bind() {}, unbind() {} }),
        Snackbar: { enqueueSnackbar: (message) => host('notify', String(message?.props?.children ?? message), false), closeSnackbar() {} },
        Locale: { getLocale: () => 'en', get: (key) => key, _dictionary: {}, formatDate: String, formatNumber: String },
        Queue: { get track() { return state().data?.item ?? null; }, nextTracks: [], prevTracks: [], queueRevision: '0' },
        Events: { platformLoaded: { on: (callback) => callback() }, webpackLoaded: { on: (callback) => callback() } },
        AppTitle: { set: async () => ({ clear() {} }), get: async () => 'Spotify', reset: async () => {}, sub: () => ({ clear() {} }) },
        classnames: (...names) => names.flat().filter((name) => typeof name === 'string' && name).join(' '),
        _platform: {},
        test: () => {},
        Config: host('theme.config'),
        Player,
        URI,
        getAudioData: () => hostAsync('cosmos.get', 'audio-attributes'),
        addToQueue: async () => {},
        removeFromQueue: async () => {},
        Platform: quiet({
            Session: { accessToken: 'fastspicetify' },
            Translations: {},
            ClipboardAPI: { copy: async () => {} },
            LocalStorageAPI: { getItem: (key) => localStorage.getItem(key), setItem: (key, value) => localStorage.setItem(key, value), clearItem: (key) => localStorage.removeItem(key) },
            UserAPI: quiet({ getUser: async () => ({ displayName: '', username: '', images: [] }), _product_state: { putOverridesValues: async () => {}, subValues: () => ({ cancel() {} }) } }),
            PlaylistAPI: quiet({ getMetadata: async () => ({ name: '', images: [] }), getContents: async () => ({ items: [] }), getEvents: () => listener }),
            LibraryAPI: quiet({ getContents: async () => ({ items: [] }), contains: async () => [false], getEvents: () => listener }),
            RootlistAPI: quiet({ getContents: async () => ({ items: [] }), getEvents: () => listener }),
            version: host('app.version'),
            PlatformData: {
                client_version_triple: host('app.version'),
                os: 'windows',
                os_name: 'windows',
                is_dev_build: false,
                app_platform: 'Win32_x86_64',
                event_sender_context_information: { client_version_int: host('app.versionInt') }
            },
            PlayerAPI: quiet({
                get _state() { return state().data; },
                getState: () => ({ ...state().data, isPaused: !state().playing, positionAsOfTimestamp: state().progress, duration: state().duration, timestamp: Date.now() }),
                getEvents: () => listener,
                _events: listener,
                _volume: { getVolume: async () => state().volume, setVolume: async (level) => host('player.command', 'setVolume', level), _events: listener },
                getQueue: async () => ({ current: state().data?.item, nextUp: [], queued: [] })
            }),
            ConnectAPI: quiet({ state: { connectionStatus: 'connected', activeDevice: null, devices: [] }, getState: () => ({ devices: [] }) }),
            History: {
                get location() { return { pathname: host('page.path'), search: '', hash: '', state: {} }; },
                entries: [],
                index: 0,
                goBack() {},
                goForward() {},
                replace: (path) => host('page.open', path?.pathname ?? path),
                push: (path) => host('page.open', path?.pathname ?? path),
                listen: (callback) => {
                    const listener = () => callback({ pathname: host('page.path') });
                    events.addEventListener('page', listener);
                    return () => events.removeEventListener('page', listener);
                }
            },
            // scripts never get the real sign-in token: the app answers Spotify requests itself
            AuthorizationAPI: { getState: () => ({ token: { accessToken: 'fastspicetify' } }) }
        }),
        colorExtractor: (uri) => hostAsync('color.extract', uri),
        CosmosAsync: Object.fromEntries(['get', 'post', 'put', 'del', 'patch', 'sub', 'head'].map((name) => [name, (url) => hostAsync('cosmos.get', url)])),
        GraphQL: { Definitions: {}, Request: async () => ({ data: null }) },
        ContextMenu: { Item: MenuItem, SubMenu: MenuItem },
        Menu: { Item: MenuItem, SubMenu: MenuItem },
        showNotification: (message, isError = false) => host('notify', String(message), isError),
        TippyProps: {},
        Tippy: (element, props) => {
            const tip = {
                setProps: (next) => {
                    Object.assign(props, next);
                    element.setAttribute('title', String(props.content ?? '').replace(/<[^>]*>/g, ''));
                },
                setContent: (content) => tip.setProps({ content }),
                show() {},
                hide() {},
                enable() {},
                disable() {},
                destroy: () => element.removeAttribute('title')
            };
            tip.setProps({});
            Object.defineProperty(element, '_tippy', { value: tip, configurable: true });
            return tip;
        },
        LocalStorage: {
            get: (key) => localStorage.getItem(key),
            set: (key, value) => localStorage.setItem(key, value),
            remove: (key) => localStorage.removeItem(key)
        }
    };

    Object.assign(globalThis.__fast, {
        playerEvent(type) {
            const data = type === 'onprogress' ? state().progress : state().data;
            events.dispatchEvent(new Event(type, { data }));
        },

        listens(type) {
            return events.has(type);
        },

        pageChanged() {
            events.dispatchEvent(new Event('page'));
            document.dispatchEvent(new Event('popstate'));
        },

        menuClick(id, uris) {
            items.get(id)?.onClick(JSON.parse(uris));
        }
    });
})();
