// stands in for @kawarp/core: the app draws the moving cover, this only passes its settings on
const { host, hostAsync } = globalThis.__fast;

export class Kawarp {
    constructor(canvas, options = {}) {
        this.canvasId = canvas.hostId;
        const settings = {};
        for(const [name, value] of Object.entries(options)) {
            settings[name] = value;
            Object.defineProperty(this, name, {
                get: () => settings[name],
                set: (next) => {
                    settings[name] = next;
                    host('warp.set', this.canvasId, { [name]: next });
                }
            });
        }
        host('warp.set', this.canvasId, settings);
    }

    loadImage(url) {
        return hostAsync('warp.image', this.canvasId, url);
    }

    start() {
        host('warp.run', this.canvasId, true);
    }

    stop() {
        host('warp.run', this.canvasId, false);
    }

    resize() {}

    renderFrame() {
        host('warp.frame', this.canvasId);
    }
}

export default Kawarp;
