// the page a theme script sees: every node lives in the host, scripts only hold ids
(() => {
    const host = (op, ...args) => {
        const reply = globalThis.__host(op, JSON.stringify(args));
        return reply === undefined ? undefined : JSON.parse(reply);
    };

    const report = (error) => {
        host('log', 'error', String(error?.message ?? error), String(error?.stack ?? ''));
    };

    const pending = new Map();
    let nextRequest = 1;
    const hostAsync = (op, ...args) => new Promise((resolve, reject) => {
        const id = nextRequest++;
        pending.set(id, { resolve, reject });
        host(op, id, ...args);
    });

    // every node a script has seen. one outside the page is only kept while the script itself holds something of
    // its tree: they hold each other through their ring, and this list lets go of them
    const nodes = new Map();
    const ring = Symbol('ring');
    let swept = false;
    const known = (id) => {
        const held = nodes.get(id);
        return held instanceof WeakRef ? held.deref() : held;
    };
    const sweep = () => {
        const live = [];
        for(const id of [...nodes.keys()]) {
            const node = known(id);
            node ? live.push(node) : nodes.delete(id);
        }
        const tops = host('node.tops', live.map((node) => node.hostId));
        const rings = new Map();
        live.forEach((node, index) => {
            const top = tops[index];
            if(!top) {
                node[ring] = undefined;
                nodes.set(node.hostId, node);
                return;
            }
            rings.has(top) || rings.set(top, []);
            rings.get(top).push(node);
            node[ring] = rings.get(top);
            nodes.set(node.hostId, new WeakRef(node));
        });
        swept = true;
        host('node.sweep', live.map((node) => node.hostId));
    };
    // what comes back into a tree is kept again, with everything in it
    const keep = (id) => {
        for(const inside of swept ? host('node.inside', id) : []) {
            const node = nodes.has(inside) && known(inside);
            node && nodes.set(inside, node);
        }
    };

    const clock = () => host('clock');

    const wrap = (id) => {
        if(!id) {
            return null;
        }
        let node = known(id);
        if(!node) {
            const Type = host('node.tag', id) === 'canvas' ? Canvas : Element;
            node = new Type(id);
            nodes.set(id, node);
        }
        return node;
    };

    const kebab = (name) => name.replace(/[A-Z]/g, (letter) => '-' + letter.toLowerCase());

    class EventTarget {
        #listeners = new Map();

        addEventListener(type, callback, options) {
            if(!this.#listeners.has(type)) {
                this.#listeners.set(type, []);
            }
            const capture = options === true || Boolean(options?.capture);
            const known = this.#listeners.get(type);
            if(!callback || known.some((one) => one.callback === callback && one.capture === capture)) {
                return;
            }
            known.push({ callback, capture, once: Boolean(options?.once) });
            options?.signal?.addEventListener?.('abort', () => this.removeEventListener(type, callback, capture));
            listening(type);
        }

        removeEventListener(type, callback, options) {
            const capture = options === true || Boolean(options?.capture);
            const known = this.#listeners.get(type);
            const index = known?.findIndex((one) => one.callback === callback && one.capture === capture) ?? -1;
            if(index >= 0) {
                known.splice(index, 1);
            }
        }

        has(type) {
            return (this.#listeners.get(type)?.length ?? 0) > 0;
        }

        dispatchEvent(event) {
            event.target ??= this;
            event.srcElement = event.target;
            // on its way down only those that asked to be first hear it, on its way up the others
            const path = this.pathOf(event);
            path.slice(1).reverse().forEach((target) => event.stopped || target.hear(event, true));
            for(const target of event.bubbles ? path : path.slice(0, 1)) {
                if(event.stopped) {
                    break;
                }
                if(target === this) {
                    target.hear(event, true);
                }
                target.hear(event, false);
            }
            return !event.defaultPrevented;
        }

        // who an event passes, from where it happened to the window
        pathOf() {
            return [this];
        }

        hear(event, capture) {
            event.currentTarget = this;
            const heard = (this.#listeners.get(event.type) ?? []).filter((one) => one.capture === capture);
            for(const one of heard) {
                if(one.once) {
                    this.removeEventListener(event.type, one.callback, one.capture);
                }
            }
            const callbacks = heard.map((one) => one.callback);
            if(!capture && typeof this['on' + event.type] === 'function') {
                callbacks.push(this['on' + event.type]);
            }
            for(const callback of callbacks) {
                if(event.stoppedNow) {
                    break;
                }
                try {
                    if((callback.handleEvent ?? callback).call(callback.handleEvent ? callback : this, event) === false && callback === this['on' + event.type]) {
                        event.preventDefault();
                    }
                } catch(error) {
                    report(error);
                }
            }
        }
    }

    // the app only sends what somebody listens for
    const heard = new Set();
    const listening = (type) => {
        if(!heard.has(type)) {
            heard.add(type);
            host('listen', String(type));
        }
    };

    class Event {
        constructor(type, init = {}) {
            Object.assign(this, init);
            this.type = type;
            this.defaultPrevented = false;
            this.timeStamp ??= clock();
        }

        get nativeEvent() { return this; }
        get cancelBubble() { return Boolean(this.stopped); }
        composedPath() { return this.target?.pathOf?.(this) ?? []; }
        initEvent(type, bubbles) { Object.assign(this, { type, bubbles }); }

        stopImmediatePropagation() {
            this.stopped = this.stoppedNow = true;
        }

        preventDefault() {
            this.defaultPrevented = true;
        }

        stopPropagation() {
            this.stopped = true;
        }
    }

    // an empty value takes the style away
    const setStyle = (id, name, value, priority = '') => {
        const text = String(value ?? '').trim();
        text ? host('style.set', id, name, text, priority) : host('style.remove', id, name);
    };

    const styleOf = (id) => new Proxy({
        get cssText() { return host('style.text', id); },
        setProperty: (name, value, priority) => setStyle(id, name, value, priority),
        getPropertyValue: (name) => host('style.get', id, name) ?? '',
        getPropertyPriority: () => '',
        removeProperty: (name) => {
            const old = host('style.get', id, name) ?? '';
            host('style.remove', id, name);
            return old;
        }
    }, {
        get: (target, name) => target[name] ?? host('style.get', id, kebab(String(name))) ?? '',
        set: (target, name, value) => {
            if(name === 'cssText') {
                host('style.clear', id);
                // a semicolon inside brackets, as in a data address, ends nothing
                (String(value).match(/(?:[^;(]|\([^)]*\))+/g) ?? []).forEach((line) => {
                    const at = line.indexOf(':');
                    if(at > 0) {
                        setStyle(id, line.slice(0, at).trim(), line.slice(at + 1).replace(/!important/, ''));
                    }
                });
                return true;
            }
            setStyle(id, String(name).startsWith('--') ? String(name) : kebab(String(name)), value);
            return true;
        }
    });

    const datasetOf = (element) => new Proxy({}, {
        get: (target, name) => element.getAttribute('data-' + kebab(String(name))) ?? undefined,
        set: (target, name, value) => {
            element.setAttribute('data-' + kebab(String(name)), value);
            return true;
        },
        deleteProperty: (target, name) => {
            element.removeAttribute('data-' + kebab(String(name)));
            return true;
        }
    });

    class ClassList {
        constructor(element) {
            this.element = element;
        }

        get names() {
            return this.element.className.split(/\s+/).filter(Boolean);
        }

        contains(name) {
            return this.names.includes(name);
        }

        add(...names) {
            this.element.className = [...new Set([...this.names, ...names])].join(' ');
        }

        remove(...names) {
            this.element.className = this.names.filter((name) => !names.includes(name)).join(' ');
        }

        item(index) {
            return this.names[index] ?? null;
        }

        get length() {
            return this.names.length;
        }

        get value() {
            return this.element.className;
        }

        forEach(callback) {
            this.names.forEach((name) => callback(name));
        }

        replace(old, next) {
            const had = this.contains(old);
            if(had) {
                this.remove(old);
                this.add(next);
            }
            return had;
        }

        [Symbol.iterator]() {
            return this.names[Symbol.iterator]();
        }

        toggle(name, force) {
            const wanted = force ?? !this.contains(name);
            wanted ? this.add(name) : this.remove(name);
            return wanted;
        }
    }

    const observers = new Set();
    // nodes are named by their numbers until somebody wants to know them
    const changed = (record) => {
        for(const observer of observers) {
            observer.offer(record);
        }
    };
    const childrenOf = (id) => observers.size ? host('node.childNodes', id) : [];

    class MutationObserver {
        #targets = [];
        #records = [];
        #callback;

        constructor(callback) {
            this.#callback = callback;
        }

        observe(target, options) {
            this.#targets.push({ target, options });
            observers.add(this);
        }

        disconnect() {
            this.#targets = [];
            this.#records = [];
            observers.delete(this);
        }

        takeRecords() {
            return this.#records.splice(0);
        }

        offer(record) {
            const wanted = this.#targets.some(({ target, options }) => {
                if(!options[record.type]) {
                    return false;
                }
                if(options.attributeFilter && !options.attributeFilter.includes(record.attributeName)) {
                    return false;
                }
                return target === record.target || (options.subtree && target.contains(record.target));
            });
            if(!wanted) {
                return;
            }
            const { added, removed, ...rest } = record;
            if(added || removed) {
                record = { ...rest, addedNodes: (added ?? []).map(wrap), removedNodes: (removed ?? []).map(wrap) };
            }
            if(this.#records.push(record) === 1) {
                Promise.resolve().then(() => {
                    const records = this.takeRecords();
                    if(records.length) {
                        this.#callback(records, this);
                    }
                }).catch(report);
            }
        }
    }

    // nothing here fades, but scripts wait for the end of a fade to clean up after it
    const FADES = ['animationend', 'transitionend', 'webkitAnimationEnd', 'webkitTransitionEnd'];

    class Element extends EventTarget {
        addEventListener(type, callback, options) {
            super.addEventListener(type, callback, options);
            if(FADES.includes(type)) {
                setTimeout(() => this.dispatchEvent(new Event(type)), 800);
            }
        }

        constructor(id) {
            super();
            if(typeof id !== 'number' || new.target.madeAs) {
                // a kind of element a script defined itself, made with `new`
                id = host('node.create', new.target.madeAs ?? 'div');
                nodes.set(id, this);
            }
            this.hostId = id;
            this.classList = new ClassList(this);
            this.dataset = datasetOf(this);
            const style = styleOf(id);
            Object.defineProperty(this, 'style', { get: () => style, set: (value) => { style.cssText = value; }, configurable: true });
        }

        pathOf() {
            const path = [];
            for(let node = this; node; node = node.parentElement) {
                path.push(node);
            }
            return path.at(-1).hostId === document.hostId ? [...path, document, windowEvents] : path;
        }

        get tagName() { return host('node.tag', this.hostId).toUpperCase(); }
        get id() { return this.getAttribute('id') ?? ''; }
        set id(value) { this.setAttribute('id', value); }
        get className() { return this.getAttribute('class') ?? ''; }
        set className(value) { this.setAttribute('class', value); }
        get children() { return host('node.children', this.hostId).map(wrap); }
        get childNodes() { return host('node.childNodes', this.hostId).map(wrap); }
        get lastChild() { return this.childNodes.at(-1) ?? null; }
        get lastElementChild() { return this.children.at(-1) ?? null; }
        get nodeName() { return this.tagName; }
        get localName() { return this.tagName.toLowerCase(); }
        get nodeType() { return this.tagName === '#TEXT' ? 3 : 1; }
        get ownerDocument() { return document; }
        get outerHTML() { return host('node.outerHtml', this.hostId); }
        get nodeValue() { return this.textContent; }
        get data() { return this.textContent; }
        set data(value) { this.textContent = value; }
        get title() { return this.getAttribute('title') ?? ''; }
        set title(value) { this.setAttribute('title', value); }
        get href() { return this.getAttribute('href') ?? ''; }
        set href(value) { this.setAttribute('href', value); }
        get src() { return this.getAttribute('src') ?? ''; }
        set src(value) { this.setAttribute('src', value); }
        get hidden() { return this.hasAttribute('hidden'); }
        set hidden(value) { this.toggleAttribute('hidden', Boolean(value)); }
        get sheet() { return new CSSStyleSheet({}, this); }
        get scrollTop() { return host('node.scroll', this.hostId)[1]; }
        set scrollTop(value) { host('node.scrollTo', this.hostId, this.scrollLeft, Number(value) || 0); }
        get scrollLeft() { return host('node.scroll', this.hostId)[0]; }
        set scrollLeft(value) { host('node.scrollTo', this.hostId, Number(value) || 0, this.scrollTop); }
        get scrollWidth() { return this.clientWidth + host('node.scroll', this.hostId)[2]; }
        get scrollHeight() { return this.clientHeight + host('node.scroll', this.hostId)[3]; }
        get offsetLeft() { return this.getBoundingClientRect().left; }
        get offsetTop() { return this.getBoundingClientRect().top; }
        get offsetParent() { return this.parentElement; }

        get previousElementSibling() {
            const siblings = this.parentElement?.children ?? [];
            return siblings[siblings.indexOf(this) - 1] ?? null;
        }

        get previousSibling() { return this.sibling(-1); }

        sibling(step) {
            const siblings = this.parentElement?.childNodes ?? [];
            return siblings[siblings.indexOf(this) + step] ?? null;
        }

        get childElementCount() { return this.children.length; }
        get firstChild() { return this.childNodes[0] ?? null; }
        get firstElementChild() { return this.children[0] ?? null; }
        get parentElement() { return wrap(host('node.parent', this.hostId)); }
        get parentNode() { return this.parentElement; }
        get isConnected() { return document.documentElement.contains(this); }
        get textContent() { return host('node.text', this.hostId); }
        get innerText() { return this.textContent; }
        get innerHTML() { return host('node.html', this.hostId); }
        get pathname() { return (this.getAttribute('href') ?? '').replace(/^[a-z]+:\/\/[^/]+/, ''); }

        get nextElementSibling() {
            const siblings = this.parentElement?.children ?? [];
            return siblings[siblings.indexOf(this) + 1] ?? null;
        }

        get nextSibling() { return this.sibling(1); }

        set textContent(value) {
            const removed = childrenOf(this.hostId);
            host('node.setText', this.hostId, String(value));
            changed({ type: 'childList', target: this, added: childrenOf(this.hostId), removed });
        }

        set innerText(value) { this.textContent = value; }

        set innerHTML(value) {
            const removed = childrenOf(this.hostId);
            host('node.setHtml', this.hostId, String(value));
            changed({ type: 'childList', target: this, added: childrenOf(this.hostId), removed });
        }

        getAttribute(name) {
            return host('node.attr', this.hostId, name) ?? null;
        }

        hasAttribute(name) {
            return this.getAttribute(name) !== null;
        }

        setAttribute(name, value) {
            host('node.setAttr', this.hostId, name, String(value));
            changed({ type: 'attributes', target: this, attributeName: name, addedNodes: [], removedNodes: [] });
        }

        removeAttribute(name) {
            host('node.removeAttr', this.hostId, name);
            changed({ type: 'attributes', target: this, attributeName: name, addedNodes: [], removedNodes: [] });
        }

        insertBefore(child, before) {
            const isNode = child instanceof EventTarget;
            const node = isNode ? child : document.createTextNode(String(child));
            // a fragment only carries its children here
            if(node.isFragment) {
                node.childNodes.forEach((inner) => this.insertBefore(inner, before));
                return node;
            }
            host('node.insert', this.hostId, node.hostId, before?.hostId ?? 0);
            keep(node.hostId);
            changed({ type: 'childList', target: this, addedNodes: [node], removedNodes: [] });
            if(globalThis.__fast.runScript && !node.ran && node.tagName === 'SCRIPT') {
                node.ran = true;
                globalThis.__fast.runScript(node.hostId);
            }
            return node;
        }

        appendChild(child) {
            return this.insertBefore(child, null);
        }

        append(...children) {
            children.forEach((child) => this.insertBefore(child, null));
        }

        prepend(...children) {
            const first = this.firstChild;
            children.forEach((child) => this.insertBefore(child, first));
        }

        remove() {
            const parent = this.parentElement;
            host('node.remove', this.hostId);
            if(parent) {
                changed({ type: 'childList', target: parent, addedNodes: [], removedNodes: [this] });
            }
        }

        removeChild(child) {
            child.remove();
            return child;
        }

        contains(other) {
            for(let node = other; node; node = node.parentElement) {
                if(node === this) {
                    return true;
                }
            }
            return false;
        }

        before(...nodes) {
            nodes.forEach((node) => this.parentElement?.insertBefore(node, this));
        }

        after(...nodes) {
            const next = this.nextSibling;
            nodes.forEach((node) => this.parentElement?.insertBefore(node, next));
        }

        replaceWith(...nodes) {
            this.before(...nodes);
            this.remove();
        }

        replaceChild(next, old) {
            this.insertBefore(next, old);
            old.remove();
            return old;
        }

        replaceChildren(...nodes) {
            this.innerHTML = '';
            this.append(...nodes);
        }

        insertAdjacentElement(where, node) {
            const place = { beforebegin: 'before', afterbegin: 'prepend', beforeend: 'append', afterend: 'after' }[where.toLowerCase()];
            this[place](node);
            return node;
        }

        insertAdjacentHTML(where, html) {
            const holder = document.createElement('div');
            holder.innerHTML = html;
            const nodes = holder.childNodes;
            const place = { beforebegin: 'before', afterbegin: 'prepend', beforeend: 'append', afterend: 'after' }[where.toLowerCase()];
            this[place](...nodes);
        }

        insertAdjacentText(where, text) {
            this.insertAdjacentElement(where, document.createTextNode(text));
        }

        cloneNode(deep) {
            const copy = document.createElement(this.tagName);
            this.getAttributeNames().forEach((name) => copy.setAttribute(name, this.getAttribute(name)));
            if(deep) {
                copy.innerHTML = this.innerHTML;
            }
            return copy;
        }

        getAttributeNames() {
            return host('node.attrNames', this.hostId);
        }

        get attributes() {
            return this.getAttributeNames().map((name) => ({ name, value: this.getAttribute(name) }));
        }

        toggleAttribute(name, force) {
            const wanted = force ?? !this.hasAttribute(name);
            wanted ? this.setAttribute(name, '') : this.removeAttribute(name);
            return wanted;
        }

        setAttributeNS(space, name, value) {
            this.setAttribute(name, value);
        }

        hasChildNodes() {
            return this.childNodes.length > 0;
        }

        getElementById(id) {
            return this.querySelector('[id="' + CSS.escape(id) + '"]');
        }

        get content() {
            return this;
        }

        getClientRects() {
            return [this.getBoundingClientRect()];
        }

        getElementsByClassName(names) {
            return this.querySelectorAll(names.trim().split(/\s+/).map((name) => '.' + CSS.escape(name)).join(''));
        }

        getElementsByTagName(name) {
            return this.querySelectorAll(name);
        }

        // the page is only a description here: nothing moves, and an animation is over at once
        animate() {
            const done = Promise.resolve();
            return { finished: done, ready: done, cancel() {}, play() {}, pause() {}, finish() {}, addEventListener() {}, playState: 'finished' };
        }

        getAnimations() {
            return [];
        }

        attachShadow() {
            return this;
        }

        focus() {
            const before = document.activeElement;
            if(before === this) {
                return;
            }
            host('node.focus', this.hostId);
            before.hostId !== document.body.hostId && before.left();
            this.dispatchEvent(new Event('focus'));
            this.dispatchEvent(new Event('focusin', { bubbles: true }));
        }

        blur() {
            if(document.activeElement === this) {
                host('node.focus', 0);
                this.left();
            }
        }

        left() {
            this.dispatchEvent(new Event('blur'));
            this.dispatchEvent(new Event('focusout', { bubbles: true }));
        }

        scrollIntoView() { host('node.reveal', this.hostId); }

        scrollTo(left, top) {
            const place = typeof left === 'object' ? left : { left, top };
            host('node.scrollTo', this.hostId, Number(place.left ?? this.scrollLeft) || 0, Number(place.top ?? this.scrollTop) || 0);
        }

        scroll(left, top) { this.scrollTo(left, top); }

        scrollBy(left, top) {
            const step = typeof left === 'object' ? left : { left, top };
            this.scrollTo(this.scrollLeft + (step.left ?? 0), this.scrollTop + (step.top ?? 0));
        }

        select() {}
        setSelectionRange() {}
        checkValidity() { return true; }
        checkVisibility() { return this.isConnected && host('node.rect', this.hostId)[2] > 0; }
        getRootNode() { return document; }
        compareDocumentPosition(other) { return this.contains(other) ? 16 : 0; }
        isSameNode(other) { return this === other; }
        normalize() {}
        setPointerCapture() {}
        releasePointerCapture() {}
        requestFullscreen() { return document.fullScreen(this); }
        showModal() {}
        close() {}
        show() {}
        play() { return Promise.reject(new Error('not available')); }
        pause() {}
        load() {}
        reset() {}

        matches(selector) {
            return host('node.matches', this.hostId, selector);
        }

        closest(selector) {
            for(let node = this; node; node = node.parentElement) {
                if(node.matches(selector)) {
                    return node;
                }
            }
            return null;
        }

        querySelector(selector) {
            return wrap(host('node.query', this.hostId, selector, false)[0]);
        }

        querySelectorAll(selector) {
            return host('node.query', this.hostId, selector, true).map(wrap);
        }

        getBoundingClientRect() {
            const [left, top, width, height] = host('node.rect', this.hostId);
            return { left, top, width, height, x: left, y: top, right: left + width, bottom: top + height };
        }

        get offsetWidth() { return this.getBoundingClientRect().width; }
        get offsetHeight() { return this.getBoundingClientRect().height; }
        get clientWidth() { return this.offsetWidth; }
        get clientHeight() { return this.offsetHeight; }

        get type() { return this.getAttribute('type') ?? (this.localName === 'input' ? 'text' : ''); }
        set type(value) { this.setAttribute('type', value); }
        get role() { return this.getAttribute('role'); }
        set role(value) { this.setAttribute('role', value); }
        get tabIndex() { return Number(this.getAttribute('tabindex') ?? -1); }
        set tabIndex(value) { this.setAttribute('tabindex', value); }
        get ariaLabel() { return this.getAttribute('aria-label'); }
        set ariaLabel(value) { this.setAttribute('aria-label', value); }
        get ariaExpanded() { return this.getAttribute('aria-expanded'); }
        get disabled() { return this.hasAttribute('disabled'); }
        set disabled(value) { this.toggleAttribute('disabled', Boolean(value)); }
        get checked() { return this.hasAttribute('checked'); }
        set checked(value) { this.toggleAttribute('checked', Boolean(value)); }
        get value() { return host('node.value', this.hostId) ?? ''; }
        set value(value) { host('node.setValue', this.hostId, String(value ?? '')); }
        get valueAsNumber() { return Number(this.value); }
        get placeholder() { return this.getAttribute('placeholder') ?? ''; }
        set placeholder(value) { this.setAttribute('placeholder', value); }
        get options() { return this.querySelectorAll('option'); }
        get selectedIndex() { return this.options.findIndex((option) => option.selected); }
        set selectedIndex(index) { this.value = this.options[index]?.value ?? ''; }
        get selectedOptions() { return this.options.filter((option) => option.selected); }
        get text() { return this.textContent; }
        set text(value) { this.textContent = value; }
        get rel() { return this.getAttribute('rel') ?? ''; }
        set rel(value) { this.setAttribute('rel', value); }

        get selected() {
            const select = this.closest('select');
            return select ? select.value === this.value : this.hasAttribute('selected');
        }

        set selected(value) {
            const select = this.closest('select');
            if(select && value) {
                select.value = this.value;
            } else {
                this.toggleAttribute('selected', Boolean(value));
            }
        }

        click() {
            if(this.disabled) {
                return;
            }
            const { left, top, width, height } = this.getBoundingClientRect();
            const event = { bubbles: true, button: 0, clientX: left + width / 2, clientY: top + height / 2 };
            if(this.dispatchEvent(new Event('click', event))) {
                host('node.clicked', this.hostId);
            }
        }
    }

    // `onclick` and the like exist on every element, set or not
    for(const type of ['click', 'dblclick', 'contextmenu', 'mousedown', 'mouseup', 'mousemove', 'mouseenter', 'mouseleave', 'mouseover', 'mouseout', 'pointerdown', 'pointerup', 'pointermove',
        'pointerenter', 'pointerleave', 'wheel', 'scroll', 'input', 'change', 'keydown', 'keyup', 'keypress', 'focus', 'blur', 'focusin', 'focusout', 'submit', 'load', 'error', 'animationend',
        'transitionend', 'dragstart', 'dragover', 'dragend', 'dragleave', 'drop', 'touchstart', 'touchend', 'touchmove']) {
        const kept = new WeakMap();
        Object.defineProperty(Element.prototype, 'on' + type, {
            get() { return kept.get(this) ?? null; },
            set(callback) {
                kept.set(this, callback);
                listening(type);
            },
            configurable: true
        });
    }

    class Canvas extends Element {
        width = 300;
        height = 150;

        getContext(kind) {
            if(kind !== '2d') {
                return null;
            }
            // what is not needed to read a cover's colours is accepted and not drawn
            const known = {
                canvas: this,
                filter: '',
                drawImage: (image, x = 0, y = 0, width = image.width, height = image.height) => {
                    host('canvas.draw', this.hostId, this.width, this.height, image.source ?? '', x, y, width, height, known.filter);
                },
                getImageData: (x, y, width, height) => ({
                    width, height, data: host('canvas.pixels', this.hostId, x, y, width, height)
                }),
                createImageData: (width, height) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) }),
                measureText: (text) => ({ width: String(text).length * 7 }),
                createLinearGradient: () => ({ addColorStop() {} }),
                createRadialGradient: () => ({ addColorStop() {} }),
                createPattern: () => null,
                getTransform: () => ({ a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 }),
                clearRect: () => host('canvas.clear', this.hostId)
            };
            return new Proxy(known, { get: (target, name) => name in target ? target[name] : () => undefined });
        }

        toDataURL() {
            return host('canvas.url', this.hostId) ?? 'data:,';
        }

        toBlob(callback) {
            callback(null);
        }
    }

    class Image extends EventTarget {
        width = 0;
        height = 0;
        naturalWidth = 0;
        naturalHeight = 0;
        style = {};
        complete = false;

        decode() {
            return Promise.resolve();
        }

        source = '';

        cloneNode() {
            const { width, height, naturalWidth, naturalHeight, complete, source } = this;
            return Object.assign(new Image(), { width, height, naturalWidth, naturalHeight, complete, source });
        }

        get src() { return this.source; }

        set src(value) {
            this.source = String(value);
            this.complete = false;
            hostAsync('image.load', this.source).then(([width, height]) => {
                this.width = this.naturalWidth = width;
                this.height = this.naturalHeight = height;
                this.complete = true;
                this.dispatchEvent(new Event('load'));
            }, () => {
                this.complete = true;
                this.dispatchEvent(new Event('error'));
            });
        }
    }

    const timers = new Map();
    const frames = new Map();
    let nextTimer = 1;
    let now = 0;
    const addTimer = (callback, delay, args, repeat) => {
        const id = nextTimer++;
        const wait = Math.max(Number(delay) || 0, repeat ? 4 : 0);
        timers.set(id, { callback, args, due: clock() + wait, repeat: repeat ? wait : 0 });
        return id;
    };

    const run = (callback, args) => {
        try {
            callback(...args);
        } catch(error) {
            report(error);
        }
    };

    class Observer {
        constructor(callback) {
            this.callback = callback;
        }

        observe(target) {
            Promise.resolve().then(() => this.callback([this.entry(target)], this)).catch(report);
        }

        unobserve() {}
        disconnect() {}
        takeRecords() { return []; }
    }

    class ResizeObserver extends Observer {
        entry(target) {
            const contentRect = target.getBoundingClientRect?.() ?? {};
            const size = [{ inlineSize: contentRect.width, blockSize: contentRect.height }];
            return { target, contentRect, contentBoxSize: size, borderBoxSize: size };
        }
    }

    class IntersectionObserver extends Observer {
        entry(target) {
            return { target, isIntersecting: true, intersectionRatio: 1, boundingClientRect: target.getBoundingClientRect() };
        }
    }

    class AbortSignal extends EventTarget {
        aborted = false;
        throwIfAborted() {}
    }

    class AbortController {
        signal = new AbortSignal();

        abort(reason) {
            this.signal.aborted = true;
            this.signal.reason = reason;
            this.signal.dispatchEvent(new Event('abort'));
        }
    }

    // a sheet a script makes is kept as the text of a style element, which the app reads
    class CSSStyleSheet {
        constructor(options, owner) {
            this.ownerNode = owner ?? document.createElement('style');
        }

        get cssRules() { return []; }
        get rules() { return []; }
        replaceSync(text) { this.ownerNode.textContent = text; }
        async replace(text) { this.replaceSync(text); return this; }
        insertRule(rule) { this.ownerNode.append(rule); return 0; }
        deleteRule() {}
    }

    class URLSearchParams {
        constructor(text = '') {
            this.pairs = String(text).replace(/^\?/, '').split('&').filter(Boolean).map((pair) => pair.split('=').map(decodeURIComponent));
        }

        get(name) { return this.pairs.find(([key]) => key === name)?.[1] ?? null; }
        has(name) { return this.get(name) !== null; }
        set(name, value) { this.pairs = [...this.pairs.filter(([key]) => key !== name), [name, String(value)]]; }
        append(name, value) { this.pairs.push([name, String(value)]); }
        toString() { return this.pairs.map((pair) => pair.map(encodeURIComponent).join('=')).join('&'); }
    }

    class URL {
        constructor(text, base) {
            const parts = String(text).match(/^([a-z][\w+.-]*:)(?:\/\/([^/?#]*))?([^?#]*)(\?[^#]*)?(#.*)?$/i);
            if(!parts) {
                if(base === undefined) {
                    throw new TypeError('invalid URL');
                }
                Object.assign(this, new URL(base));
                this.pathname = String(text).split(/[?#]/)[0];
            } else {
                [, this.protocol, this.host = '', this.pathname, this.search = '', this.hash = ''] = parts;
                this.hostname = this.host;
                this.origin = this.protocol + '//' + this.host;
            }
            this.searchParams = new URLSearchParams(this.search ?? '');
        }

        get href() { return this.origin + this.pathname + (this.search ?? '') + (this.hash ?? ''); }
        toString() { return this.href; }
        static canParse(text, base) {
            try {
                return Boolean(new URL(text, base));
            } catch {
                return false;
            }
        }
        static createObjectURL() { return 'blob:none'; }
        static revokeObjectURL() {}
    }

    const document = new class extends EventTarget {
        hostId = host('node.root');
        pathOf() { return [this, windowEvents]; }
        readyState = 'complete';
        get documentElement() { return wrap(this.hostId); }
        get body() { return this.querySelector('body'); }
        get head() { return this.querySelector('head'); }
        createElement(tag) { return wrap(host('node.create', String(tag).toLowerCase())); }
        createElementNS(space, tag) { return this.createElement(tag); }
        createComment() { return this.createTextNode(''); }
        createDocumentFragment() {
            const fragment = this.createElement('fragment');
            fragment.isFragment = true;
            return fragment;
        }
        createRange() {
            return {
                createContextualFragment: (html) => {
                    const fragment = this.createDocumentFragment();
                    fragment.innerHTML = html;
                    return fragment;
                },
                selectNode(node) { this.node = node; },
                selectNodeContents(node) { this.node = node; },
                getBoundingClientRect() { return this.node.getBoundingClientRect(); },
                getClientRects() { return this.node.getClientRects(); },
                setStart() {}, setEnd() {}, collapse() {}, detach() {}
            };
        }
        createTreeWalker() { return { nextNode: () => null }; }
        createEvent() { return new Event(''); }
        importNode(node, deep) { return node.cloneNode(deep); }
        getElementsByClassName(names) { return this.documentElement.getElementsByClassName(names); }
        getElementsByTagName(name) { return this.querySelectorAll(name); }
        elementFromPoint() { return null; }
        execCommand() { return false; }
        hasFocus() { return !this.hidden; }
        get images() { return this.querySelectorAll('img'); }
        get scripts() { return []; }
        get forms() { return []; }
        async exitFullscreen() { return this.fullScreen(null); }
        fullscreenElement = null;

        async fullScreen(element) {
            this.fullscreenElement = element;
            host('player.command', 'fullScreen', Boolean(element));
            this.dispatchEvent(new Event('fullscreenchange'));
        }
        contains(node) { return this.documentElement.contains(node); }
        get activeElement() { return wrap(host('node.active')) ?? this.body; }
        get hidden() { return host('window.hidden'); }
        get visibilityState() { return this.hidden ? 'hidden' : 'visible'; }
        get styleSheets() { return []; }
        get adoptedStyleSheets() { return this.adopted ?? []; }
        set adoptedStyleSheets(sheets) {
            this.adopted = sheets;
            sheets.filter((sheet) => !sheet.ownerNode.parentElement).forEach((sheet) => this.head.append(sheet.ownerNode));
        }
        fonts = { ready: Promise.resolve(), add() {}, load: async () => [], check: () => true, addEventListener() {} };
        title = 'Spotify';
        cookie = '';
        defaultView = globalThis;
        nodeType = 9;
        createTextNode(text) { return wrap(host('node.createText', String(text))); }
        getElementById(id) { return this.querySelector('[id="' + String(id).replace(/["\\]/g, '\\$&') + '"]'); }
        querySelector(selector) { return wrap(host('node.query', 0, selector, false)[0]); }
        querySelectorAll(selector) { return host('node.query', 0, selector, true).map(wrap); }
    };

    const windowEvents = new EventTarget();
    const media = [];
    const defined = new Map();
    Object.assign(globalThis, {
        window: globalThis,
        self: globalThis,
        document,
        Event,
        CustomEvent: Event,
        EventTarget,
        HTMLElement: Element,
        ...Object.fromEntries(['Input', 'Button', 'Div', 'Span', 'Image', 'Style', 'Anchor', 'Link', 'Video', 'Media', 'Select', 'TextArea'].map((kind) => ['HTML' + kind + 'Element', Element])),
        HTMLCanvasElement: Canvas,
        Document: Element,
        Text: Element,
        customElements: {
            define: (name, Type) => {
                Type.madeAs = name;
                defined.set(name, Type);
            },
            get: (name) => defined.get(name),
            whenDefined: async (name) => defined.get(name)
        },
        Path2D: class {},
        TextEncoder: class {
            encode(text) { return Uint8Array.from(unescape(encodeURIComponent(text)), (c) => c.charCodeAt(0)); }
        },
        TextDecoder: class {
            decode(bytes) { return decodeURIComponent(escape(String.fromCharCode(...new Uint8Array(bytes.buffer ?? bytes)))); }
        },
        // no sound to analyse: an audio graph can be built, and stays silent
        AudioContext: class {
            constructor() {
                return new Proxy({ state: 'suspended', currentTime: 0, sampleRate: 48000, destination: {} }, {
                    get: (target, name) => name in target ? target[name] : () => new Proxy({ gain: { value: 0 }, frequencyBinCount: 128 }, { get: (node, key) => node[key] ?? (() => {}) })
                });
            }
        },
        Intl: {
            NumberFormat: class { constructor(locale) { this.format = String; } },
            DateTimeFormat: class { format(date) { return new Date(date).toDateString(); } resolvedOptions() { return { timeZone: 'UTC', locale: 'en' }; } },
            Segmenter: class { segment(text) { return [...text].map((segment, index) => ({ segment, index })); } }
        },
        SVGElement: Element,
        Node: Element,
        ResizeObserver,
        IntersectionObserver,
        AbortController,
        AbortSignal,
        CSSStyleSheet,
        URL,
        URLSearchParams,
        MouseEvent: Event,
        KeyboardEvent: Event,
        PointerEvent: Event,
        InputEvent: Event,
        CSS: { supports: () => true, escape: (text) => String(text).replace(/[^\w-]/g, '\\$&'), registerProperty() {} },
        DOMParser: class {
            parseFromString(html) {
                const page = document.createElement('html');
                page.innerHTML = html;
                return Object.assign(page, { documentElement: page.firstElementChild ?? page, body: page });
            }
        },
        XMLSerializer: class {
            serializeToString(node) { return node.outerHTML; }
        },
        navigator: {
            userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140.0.0.0 Spotify/1.3.5 Safari/537.36',
            platform: 'Win32', language: 'en', languages: ['en'], onLine: true, hardwareConcurrency: 8, maxTouchPoints: 0,
            clipboard: { writeText: async () => {}, readText: async () => '' }
        },
        location: { pathname: '/', href: 'https://xpui.app.spotify.com/', origin: 'https://xpui.app.spotify.com', host: 'xpui.app.spotify.com', search: '', hash: '', reload() {} },
        history: { pushState() {}, replaceState() {}, back() {}, forward() {}, state: null },
        screen: { get width() { return innerWidth; }, get height() { return innerHeight; } },
        crypto: {
            randomUUID: () => 'xxxxxxxx-xxxx-4xxx-8xxx-xxxxxxxxxxxx'.replace(/x/g, () => Math.floor(Math.random() * 16).toString(16)),
            getRandomValues: (list) => list.map(() => Math.floor(Math.random() * 256))
        },
        queueMicrotask: (callback) => { Promise.resolve().then(callback).catch(report); },
        requestIdleCallback: (callback) => addTimer(() => callback({ didTimeout: false, timeRemaining: () => 8 }), 50, [], false),
        cancelIdleCallback: (id) => { timers.delete(id); },
        structuredClone: (value) => JSON.parse(JSON.stringify(value)),
        getSelection: () => ({ toString: () => '', removeAllRanges() {}, addRange() {}, rangeCount: 0 }),
        alert() {},
        confirm: () => false,
        prompt: () => null,
        scrollTo() {},
        Element,
        Image,
        MutationObserver,
        addEventListener: (type, callback, options) => windowEvents.addEventListener(type, callback, options),
        removeEventListener: (type, callback, options) => windowEvents.removeEventListener(type, callback, options),
        dispatchEvent: (event) => windowEvents.dispatchEvent(event),
        getComputedStyle: (element) => new Proxy({
            getPropertyValue: (name) => host('style.computed', element.hostId, name) ?? ''
        }, {
            get: (target, name) => target[name] ?? host('style.computed', element.hostId, kebab(String(name))) ?? ''
        }),
        setTimeout: (callback, delay, ...args) => addTimer(callback, delay, args, false),
        setInterval: (callback, delay, ...args) => addTimer(callback, delay, args, true),
        clearTimeout: (id) => { timers.delete(id); },
        clearInterval: (id) => { timers.delete(id); },
        requestAnimationFrame: (callback) => {
            const id = nextTimer++;
            frames.set(id, callback);
            return id;
        },
        cancelAnimationFrame: (id) => { frames.delete(id); },
        performance: { now: clock, mark() {}, measure() {}, getEntriesByName: () => [], timeOrigin: Date.now() },
        matchMedia: (query) => {
            const list = new EventTarget();
            list.media = query;
            list.matches = host('media.matches', query);
            media.push(list);
            return list;
        },
        localStorage: {
            getItem: (key) => host('storage.get', String(key)) ?? null,
            setItem: (key, value) => host('storage.set', String(key), String(value)),
            removeItem: (key) => host('storage.remove', String(key)),
            clear: () => host('storage.clear')
        },
        sessionStorage: { getItem: () => null, setItem() {}, removeItem() {}, clear() {} },
        fetch: async (url, init = {}) => {
            const reply = await hostAsync('fetch', String(url), init.method ?? 'GET', init.body ?? null);
            return {
                ok: reply.status >= 200 && reply.status < 300,
                status: reply.status,
                text: async () => reply.body,
                json: async () => JSON.parse(reply.body)
            };
        },
        console: Object.fromEntries(['log', 'info', 'warn', 'error', 'debug'].map((level) => [
            level, (...parts) => { host('log', level, parts.map((part) => part?.message ?? String(part)).join(' '), ''); }
        ]))
    });

    for(const [name, axis] of [['innerWidth', 0], ['innerHeight', 1], ['devicePixelRatio', 2]]) {
        Object.defineProperty(globalThis, name, { get: () => host('window.size')[axis] });
    }

    // the engine has no locale data: dates are written the English way, with the parts asked for
    const monthNames = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
    const plainDate = Date.prototype.toLocaleDateString;
    Date.prototype.toLocaleDateString = Date.prototype.toLocaleString = function(locale, options) {
        if(!options?.year && !options?.month && !options?.day) {
            return plainDate.call(this);
        }
        const name = monthNames[this.getMonth()];
        const month = { long: name, short: name.slice(0, 3), narrow: name[0] }[options.month] ?? String(this.getMonth() + 1);
        const parts = [options.month && month, options.day && String(this.getDate()), options.year && String(this.getFullYear())];
        return parts.filter(Boolean).join(' ');
    };

    // what the host calls: the app drives time, so an idle theme costs no frames
    globalThis.__fast = {
        host,
        hostAsync,
        EventTarget,
        Event,
        report,
        wrap,
        sweep,

        // runs what is due and answers how long until the next call, or -1
        tick(time, painting) {
            now = time;
            for(const [id, timer] of [...timers]) {
                if(timer.due > now || !timers.has(id)) {
                    continue;
                }
                if(timer.repeat) {
                    timer.due = now + timer.repeat;
                } else {
                    timers.delete(id);
                }
                run(timer.callback, timer.args);
            }
            if(painting) {
                const batch = [...frames.values()];
                frames.clear();
                batch.forEach((callback) => run(callback, [now]));
            }
            if(frames.size) {
                return 0;
            }
            return timers.size ? Math.max(0, Math.min(...[...timers.values()].map((timer) => timer.due)) - now) : -1;
        },

        settle(id, ok, json) {
            const request = pending.get(id);
            pending.delete(id);
            ok ? request?.resolve(JSON.parse(json)) : request?.reject(new Error(json));
        },

        nodeEvent(id, type, init) {
            const event = new Event(type, { bubbles: true, ...JSON.parse(init) });
            return !(wrap(id) ?? document).dispatchEvent(event);
        },

        // the app rebuilt part of its own interface, e.g. after changing page
        nodeChanged(id) {
            changed({ type: 'childList', target: wrap(id), addedNodes: [], removedNodes: [] });
        },

        windowEvent(type) {
            (type === 'visibilitychange' ? document : windowEvents).dispatchEvent(new Event(type));
        },

        mediaChanged() {
            for(const list of media) {
                const matches = host('media.matches', list.media);
                if(matches !== list.matches) {
                    list.matches = matches;
                    list.dispatchEvent(new Event('change', { matches }));
                }
            }
        }
    };
})();
