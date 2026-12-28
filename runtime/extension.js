// what extensions get on top of what themes do: menus, popups, shortcuts, real React and the account's library.
// the app answers every question itself, so an extension never holds the sign-in
(() => {
    const { host, hostAsync, EventTarget, Event, report } = globalThis.__fast;
    const { preact, preactHooks, preactCompat } = globalThis;
    const state = () => host('player.state');
    const command = (name, ...args) => host('player.command', name, ...args);
    const strip = (html) => String(html ?? '').replace(/<[^>]*>/g, '').trim();
    const isElement = (value) => Boolean(value) && typeof value === 'object' && 'type' in value && 'props' in value;

    // React
    const React = { ...preactCompat, ...preactHooks, version: '18.3.1' };
    const ReactDOM = {
        ...preactCompat,
        render: preactCompat.render,
        createRoot: (place) => ({
            render: (element) => preactCompat.render(element, place),
            unmount: () => preactCompat.unmountComponentAtNode(place)
        })
    };
    const toHtml = (element) => {
        const place = document.createElement('div');
        preactCompat.render(element, place);
        const html = place.innerHTML;
        preactCompat.unmountComponentAtNode(place);
        return html;
    };
    const wordsOf = (value) => {
        if(isElement(value)) {
            return strip(toHtml(value));
        }
        return Array.isArray(value) ? value.map(wordsOf).join('') : strip(value);
    };

    // icons by the names Spotify gives them, drawn anew on a 16 by 16 sheet
    const icons = {
        'album': '<path d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm0 1.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11zM8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4z"/>',
        'artist': '<path d="M8 1a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zm0 8.5c-3.6 0-6.5 2-6.5 4.5v1h13v-1c0-2.5-2.9-4.5-6.500-4.5z"/>',
        'block': '<path d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm0 1.500c1.200 0 2.300.400 3.200 1L3.500 11.200A5.500 5.500 0 0 1 8 2.500zm0 11c-1.200 0-2.300-.400-3.200-1l7.700-7.700A5.500 5.500 0 0 1 8 13.500z"/>',
        'chart-down': '<path d="M1 2.500 2.500 1 7 5.500l2-2 4.500 4.500V5H15v6H9V9.500h3L9 6.500l-2 2z"/>',
        'chart-up': '<path d="M1 13.500 2.500 15 7 10.500l2 2L13.500 8v3H15V5H9v1.500h3L9 9.500l-2-2z"/>',
        'check': '<path d="M13.500 3 6 10.500 2.500 7 1 8.500l5 5 9-9z"/>',
        'chevron-down': '<path d="m2 5 1-1 5 5 5-5 1 1-6 6z"/>',
        'chevron-left': '<path d="m11 2 1 1-5 5 5 5-1 1-6-6z"/>',
        'chevron-right': '<path d="m5 2-1 1 5 5-5 5 1 1 6-6z"/>',
        'chevron-up': '<path d="m2 11 1 1 5-5 5 5 1-1-6-6z"/>',
        'clock': '<path d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm0 1.500a5.500 5.500 0 1 1 0 11 5.500 5.500 0 0 1 0-11zM7.300 4v4.300l3 3 1-1-2.500-2.600V4z"/>',
        'copy': '<path d="M5 1h9v10h-2.500v3H2V4h3zm1.500 1.500V4h5v5.500h1v-7zm-3 3v7H10v-7z"/>',
        'download': '<path d="M7.200 1h1.600v7l2.700-2.700 1.100 1.100L8 11 3.400 6.400l1.100-1.100L7.200 8zM2 13h12v1.500H2z"/>',
        'edit': '<path d="m11.500 1 3.500 3.500L5.500 14H2v-3.500zM3.500 11v1.500H5L12.900 4.500l-1.400-1.400z"/>',
        'enhance': '<path d="M6 1 7.500 5.500 12 7 7.500 8.500 6 13 4.500 8.500 0 7l4.500-1.500zM12.500 9l.800 2.200 2.200.800-2.200.800-.800 2.200-.800-2.200-2.200-.800 2.200-.800z"/>',
        'external-link': '<path d="M9 1h6v6h-1.500V3.600L7.500 9.500l-1-1 6-6H9zM2 3h5v1.500H3.500v8h8V9H13v5H2z"/>',
        'heart': '<path d="M8 14 2.200 8.300A3.900 3.900 0 0 1 8 3.100a3.900 3.900 0 0 1 5.800 5.200zm0-2.100 4.700-4.700a2.400 2.400 0 0 0-3.600-3.100L8 5.300 6.900 4.100a2.400 2.400 0 0 0-3.600 3.100z"/>',
        'heart-active': '<path d="M8 14 2.200 8.300A3.900 3.900 0 0 1 8 3.100a3.900 3.900 0 0 1 5.800 5.200z"/>',
        'locked': '<path d="M4.500 7V4.500a3.500 3.500 0 0 1 7 0V7H13v8H3V7zM6 7h4V4.500a2 2 0 0 0-4 0z"/>',
        'lyrics': '<path d="M11 1a4 4 0 0 0-3.900 5L1 13l2 2 7-6.100A4 4 0 1 0 11 1zm0 1.500a2.500 2.500 0 1 1 0 5 2.500 2.500 0 0 1 0-5z"/>',
        'menu': '<path d="M1 3h14v1.500H1zm0 4.300h14v1.500H1zM1 11.500h14V13H1z"/>',
        'minimize': '<path d="M6.500 1v5.500H1V5h2.900L1 2l1-1 3 2.900V1zM9.500 15V9.500H15V11h-2.900l2.900 3-1 1-3-2.900V15z"/>',
        'more': '<path d="M3 6.500a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3zm5 0a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3zm5 0a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3z"/>',
        'mute': '<path d="M1 5.500h3L8.500 2v12L4 10.500H1zM10 6l1-1 1.700 1.700L14.500 5l1 1-1.800 1.800 1.800 1.700-1 1-1.800-1.700L11 10.500l-1-1 1.700-1.700z"/>',
        'pause': '<path d="M3 2h3.500v12H3zm6.500 0H13v12H9.500z"/>',
        'play': '<path d="M3.500 1.500 14 8 3.500 14.500z"/>',
        'playlist': '<path d="M1 3h9v1.500H1zm0 4h9v1.500H1zm0 4h6v1.500H1zM12 3h3v1.500h-1.500V12a2 2 0 1 1-1.500-1.900z"/>',
        'playlist-folder': '<path d="M1 2.500h5l1.500 2H15v9H1zM2.500 4v8h11V6H6.700L5.200 4z"/>',
        'plus': '<path d="M7.200 1h1.600v6.200H15v1.600H8.800V15H7.200V8.800H1V7.200h6.200z"/>',
        'projector': '<path d="M1 2h14v9.500H9.500l2 3H9.700L8 12l-1.700 2.500H4.500l2-3H1zm1.500 1.500V10h11V3.500z"/>',
        'queue': '<path d="M1 2h14v4.500H1zm0 7h14v1.500H1zm0 4h14v1.500H1z"/>',
        'repeat': '<path d="M4 3h8a3 3 0 0 1 3 3v3h-1.500V6A1.500 1.500 0 0 0 12 4.500H4A1.500 1.500 0 0 0 2.500 6v4A1.500 1.500 0 0 0 4 11.500h4V10l3 2.300L8 14.500V13H4a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z"/>',
        'repeat-once': '<path d="M4 3h8a3 3 0 0 1 3 3v3h-1.500V6A1.500 1.500 0 0 0 12 4.500H4A1.500 1.500 0 0 0 2.500 6v4A1.500 1.500 0 0 0 4 11.500h4V10l3 2.300L8 14.500V13H4a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3zm3.500 3h1.300v4.500H7.500z"/>',
        'search': '<path d="M7 1a6 6 0 1 0 3.700 10.700L14 15l1-1-3.300-3.300A6 6 0 0 0 7 1zm0 1.500a4.500 4.500 0 1 1 0 9 4.500 4.500 0 0 1 0-9z"/>',
        'shuffle': '<path d="M11 1.500 15 4.200 11 7V5h-1L4.500 12H1v-1.500h2.800L9.300 3.500H11zM1 4h3.500l2 2.500-1 1.300L3.800 5.500H1zm7.500 5L10 10.500h1v-2l4 2.800-4 2.700v-2H9.300L7.500 10.200z"/>',
        'skip-back': '<path d="M3 2h1.500v5L13 2v12L4.500 9v5H3z"/>',
        'skip-forward': '<path d="M13 2h-1.500v5L3 2v12l8.500-5v5H13z"/>',
        'spotify': '<path d="M8 1a7 7 0 1 0 0 14A7 7 0 0 0 8 1zm3 10.200c-2-1.200-4.300-1.400-7-.800l-.200-1c3-.700 5.600-.400 7.700.900zm1-2.200C9.700 7.600 6.700 7.300 3.800 8.200l-.300-1.100c3.300-1 6.700-.600 9.200.900z"/>',
        'subtitles': '<path d="M1 2.500h14v11H1zM2.500 4v8h11V4zM4 8.500h5V10H4zm6 0h2V10h-2z"/>',
        'volume': '<path d="M1 5.500h3L8.500 2v12L4 10.500H1zm9 .200a3.200 3.200 0 0 1 0 4.600zm0-3.700a6.300 6.300 0 0 1 0 12v-1.600a4.800 4.800 0 0 0 0-8.800z"/>',
        'x': '<path d="m2.500 1.500 5.500 5.500 5.500-5.500 1 1L9 8l5.500 5.500-1 1L8 9l-5.500 5.500-1-1L7 8 1.500 2.500z"/>'
    };
    const iconOf = (icon) => {
        const text = String(icon || '');
        if(!text || text.startsWith('<svg') || text.trimStart().startsWith('<svg')) {
            return text;
        }
        const inside = text.trimStart().startsWith('<') ? text : icons[text];
        return inside ? '<svg height="16" width="16" viewBox="0 0 16 16" fill="currentColor">' + inside + '</svg>' : '';
    };

    // addresses of songs, albums and the rest
    const Type = {
        EMPTY: 'empty', ALBUM: 'album', AD: 'ad', APP: 'app', APPLICATION: 'application', ARTIST: 'artist', AUDIO_FILE: 'audiofile', CANVAS: 'canvas', COLLECTION: 'collection',
        CONTEXT_GROUP: 'context-group', DAILY_MIX: 'dailymix', EPISODE: 'episode', FOLDER: 'folder', FOLLOWERS: 'followers', FOLLOWING: 'following', IMAGE: 'image', LOCAL: 'local',
        LOCAL_ALBUM: 'local-album', LOCAL_ARTIST: 'local-artist', LOCAL_TRACK: 'local', PLAYLIST: 'playlist', PLAYLIST_V2: 'playlist-v2', PRERELEASE: 'prerelease', PROFILE: 'profile',
        QUEUE: 'queue', RADIO: 'radio', SEARCH: 'search', SHOW: 'show', SOCIAL_SESSION: 'socialsession', STATION: 'station', TRACK: 'track', TOPLIST: 'toplist', USER_TOPLIST: 'user-toplist'
    };

    class URI {
        constructor(type, parts = {}) {
            Object.assign(this, { type, hasBase62Id: true }, parts);
            if(parts.id !== undefined) {
                this._base62Id = parts.id;
            }
        }

        static fromString(value) {
            const text = String(value?.uri ?? value ?? '').replace(/^https?:\/\/open\.spotify\.com\/(intl-\w+\/)?/, '/').split(/[?#]/)[0];
            const parts = text.startsWith('spotify:') ? text.split(':').slice(1) : text.startsWith('/') ? text.split('/').slice(1) : [];
            // `spotify:user:name:playlist:id` is the old way to write a playlist
            if(parts[0] === 'user' && parts[2] === 'playlist') {
                parts.splice(0, 2);
            }
            const [kind, id, ...rest] = parts;
            if(!kind) {
                throw new TypeError('Argument `uri` must be a string or a non-null object.');
            }
            if(parts[0] === 'user' && parts[2]) {
                return new URI(parts[2] === 'collection' ? 'collection' : parts[2], { username: id, id: parts[3], category: parts[2] === 'collection' ? 'tracks' : undefined });
            }
            if(kind === 'collection') {
                return new URI('collection', { category: id ?? 'tracks', id: undefined });
            }
            if(kind === 'local') {
                const [album, track, duration] = rest;
                const plain = (text) => decodeURIComponent((text ?? '').replace(/\+/g, ' '));
                return new URI('local', { artist: plain(id), album: plain(album), track: plain(track), duration: Number(duration), text });
            }
            if(kind === 'playlist') {
                return new URI('playlist-v2', { id });
            }
            if(kind === 'search') {
                return new URI('search', { query: decodeURIComponent([id, ...rest].join(':')) });
            }
            const known = Object.values(Type).includes(kind) || kind === 'user';
            return new URI(kind === 'user' ? 'profile' : known ? kind : 'application', known ? { id, username: kind === 'user' ? id : undefined, args: rest } : { id: kind });
        }

        static from(value) {
            if(value instanceof URI) {
                return value;
            }
            try {
                return URI.fromString(value);
            } catch {
                return null;
            }
        }

        get kind() {
            return { 'playlist-v2': 'playlist', profile: 'user' }[this.type] ?? this.type;
        }

        toURI() {
            if(this.type === 'local') {
                return this.text;
            }
            if(this.type === 'collection') {
                return this.username ? 'spotify:user:' + this.username + ':collection' : 'spotify:collection:' + this.category;
            }
            if(this.type === 'application') {
                return 'spotify:app:' + this.id;
            }
            return 'spotify:' + this.kind + ':' + (this.query ? encodeURIComponent(this.query) : this.id);
        }

        toURLPath(slash) {
            const path = this.type === 'collection' ? 'collection/' + this.category : this.type === 'application' ? this.id : this.kind + '/' + (this.query ? encodeURIComponent(this.query) : this.id);
            return (slash ? '/' : '') + path;
        }

        toURL() { return 'https://open.spotify.com' + this.toURLPath(true); }
        toOpenURL() { return this.toURL(); }
        toPlayURL() { return this.toURL(); }
        getPath() { return this.toURLPath(false); }
        getBase62Id() { return this.id; }
        toString() { return this.toURI(); }
        equals(other) { return this.toURI() === URI.from(other)?.toURI(); }
        static idToHex(id) { return id; }
        static hexToId(id) { return id; }
        static isSameIdentity(one, other) { return URI.from(one)?.id === URI.from(other)?.id; }
    }
    URI.Type = Type;
    for(const [name, type] of Object.entries({
        Album: 'album', Artist: 'artist', Track: 'track', Episode: 'episode', Show: 'show', Folder: 'folder', Collection: 'collection', LocalTrack: 'local', Local: 'local', Playlist: 'playlist-v2',
        PlaylistV2: 'playlist-v2', PlaylistV1OrV2: 'playlist-v2', PlaylistV1: 'playlist', Profile: 'profile', Search: 'search', Station: 'station', Radio: 'radio', Application: 'application',
        DailyMix: 'dailymix', Image: 'image', Queue: 'queue', Ad: 'ad', Toplist: 'toplist', LocalAlbum: 'local-album', LocalArtist: 'local-artist', Concert: 'concert', Prerelease: 'prerelease'
    })) {
        URI['is' + name] = (value) => URI.from(value)?.type === type;
    }
    const idOf = (uri) => URI.from(uri)?.id ?? String(uri).split(/[:/]/).at(-1);
    Object.assign(URI, {
        trackURI: (id) => new URI('track', { id }), albumURI: (id) => new URI('album', { id }), artistURI: (id) => new URI('artist', { id }), playlistV2URI: (id) => new URI('playlist-v2', { id }),
        episodeURI: (id) => new URI('episode', { id }), showURI: (id) => new URI('show', { id }), collectionURI: (username, category) => new URI('collection', { username, category }),
        searchURI: (query) => new URI('search', { query }), profileURI: (username) => new URI('profile', { id: username, username }), folderURI: (username, id) => new URI('folder', { username, id })
    });

    // Spotify's public address for data, asked by the app with its own sign-in
    const WEB = 'https://api.spotify.com/v1';
    const ask = async (path) => {
        // a playlist's songs have another address now, and stand in another field
        const answer = await hostAsync('spotify.get', path.replace(/^(\/playlists\/[^/?]+)\/tracks/, '$1/items'));
        answer?.items?.forEach?.((row) => {
            if(row && row.item && !row.track) {
                row.track = row.item;
            }
        });
        return answer;
    };
    const whole = async (path) => {
        const found = [];
        for(let offset = 0, total = 1; offset < total;) {
            const page = await ask(path + (path.includes('?') ? '&' : '?') + 'limit=50&offset=' + offset);
            if(!page?.items?.length) {
                break;
            }
            found.push(...page.items);
            total = page.total ?? found.length;
            offset += page.items.length;
        }
        return found;
    };
    const withQuery = (url, query) => {
        const pairs = Object.entries(query ?? {}).map(([name, value]) => encodeURIComponent(name) + '=' + encodeURIComponent(value));
        return pairs.length ? url + (url.includes('?') ? '&' : '?') + pairs.join('&') : url;
    };

    const playlistItems = async (uri) => (await whole('/playlists/' + idOf(uri) + '/items')).map((row, index) => {
        const item = row.track ?? row.item;
        return item && {
            uri: item.uri, uid: idOf(uri) + '-' + index, name: item.name, type: item.type ?? 'track', isPlayable: item.is_playable !== false, isLocal: Boolean(item.is_local), addedAt: row.added_at,
            addedBy: { uri: 'spotify:user:' + row.added_by?.id }, duration: { milliseconds: item.duration_ms }, isExplicit: Boolean(item.explicit), album: item.album && { name: item.album.name, uri: item.album.uri, images: item.album.images },
            artists: (item.artists ?? []).map(({ name, uri }) => ({ name, uri }))
        };
    }).filter(Boolean);
    const likedTracks = async () => (await whole('/me/tracks')).map(({ track, added_at }) => ({
        uri: track.uri, uid: track.id, name: track.name, type: 'track', isPlayable: track.is_playable !== false, addedAt: added_at, duration: { milliseconds: track.duration_ms }, isExplicit: Boolean(track.explicit),
        album: { name: track.album?.name, uri: track.album?.uri, images: track.album?.images }, artists: track.artists.map(({ name, uri }) => ({ name, uri }))
    }));
    const sources = (images) => ({ sources: (images ?? []).map(({ url, width, height }) => ({ url, width, height })) });
    const graphTrack = (track) => ({
        uri: track.uri, name: track.name, trackNumber: track.track_number, discNumber: track.disc_number, duration: { totalMilliseconds: track.duration_ms }, playability: { playable: track.is_playable !== false },
        contentRating: { label: track.explicit ? 'EXPLICIT' : 'NONE' }, albumOfTrack: track.album && { uri: track.album.uri, name: track.album.name, coverArt: sources(track.album.images) },
        artists: { items: track.artists.map((artist) => ({ uri: artist.uri, profile: { name: artist.name } })) }
    });
    const graphAlbum = async (uri) => {
        const id = idOf(uri);
        const [album, tracks] = await Promise.all([ask('/albums/' + id), whole('/albums/' + id + '/tracks')]);
        const items = tracks.map((track) => ({ uid: track.id, track: graphTrack({ ...track, album }) }));
        const day = [album.release_date, '01', '01'].join('-').split('-').slice(0, 3).join('-');
        return {
            albumUnion: {
                uri, name: album.name, type: album.album_type?.toUpperCase(), label: album.label, playability: { playable: true }, coverArt: sources(album.images), tracksV2: { items, totalCount: items.length },
                tracks: { items, totalCount: items.length }, date: { isoString: day + 'T00:00:00Z', precision: album.release_date_precision?.toUpperCase() ?? 'DAY' },
                artists: { items: album.artists.map((artist) => ({ uri: artist.uri, profile: { name: artist.name } })) }
            }
        };
    };
    const graphArtist = async (uri) => {
        const id = idOf(uri);
        const [artist, top] = await Promise.all([ask('/artists/' + id), ask('/artists/' + id + '/top-tracks').catch(() => ({ tracks: [] }))]);
        return {
            artistUnion: {
                uri, id, profile: { name: artist.name }, stats: { followers: artist.followers?.total }, visuals: { avatarImage: artist.images?.length ? sources(artist.images) : null, headerImage: artist.images?.length ? sources(artist.images) : null, gallery: { items: [] } },
                discography: { topTracks: { items: (top.tracks ?? []).map((track) => ({ uid: track.id, track: graphTrack(track) })) } }
            }
        };
    };
    const graphReleases = async (uri) => {
        const albums = await whole('/artists/' + idOf(uri) + '/albums?include_groups=album,single');
        const kind = (album) => album.album_type === 'single' && album.total_tracks > 3 ? 'EP' : album.album_type.toUpperCase();
        const items = albums.map((album) => ({ releases: { items: [{ uri: album.uri, id: album.id, name: album.name, type: kind(album), coverArt: sources(album.images), tracks: { totalCount: album.total_tracks } }] } }));
        return { artistUnion: { uri, discography: { all: { items, totalCount: items.length } } } };
    };
    const graph = {
        getAlbum: ({ uri }) => graphAlbum(uri),
        queryAlbumTracks: ({ uri }) => graphAlbum(uri),
        getAlbumNameAndTracks: ({ uri }) => graphAlbum(uri),
        queryArtistOverview: ({ uri }) => graphArtist(uri),
        queryArtistMinimal: ({ uri }) => graphArtist(uri),
        queryNpvArtist: ({ artistUri }) => graphArtist(artistUri),
        queryArtistDiscographyAll: ({ uri }) => graphReleases(uri),
        getTrack: async ({ uri }) => ({ trackUnion: graphTrack(await ask('/tracks/' + idOf(uri))) }),
        getTrackName: async ({ uri }) => ({ trackUnion: graphTrack(await ask('/tracks/' + idOf(uri))) }),
        getEpisodeName: async ({ uri }) => ({ episodeUnionV2: await ask('/episodes/' + idOf(uri)) }),
        getPodcastOrBookName: async ({ uri }) => ({ podcastUnionV2: await ask('/shows/' + idOf(uri)) }),
        fetchPlaylistMetadata: async ({ uri }) => ({ playlistV2: await ask('/playlists/' + idOf(uri)) }),
        decorateContextTracks: async ({ uris }) => ({ tracks: await Promise.all(uris.slice(0, 50).map(async (uri) => graphTrack(await ask('/tracks/' + idOf(uri))))) })
    };
    const GraphQL = {
        Definitions: Object.fromEntries(Object.keys(graph).map((name) => [name, { name, operation: 'query', sha256Hash: '', value: null }])),
        Request: async (definition, variables = {}) => {
            const answer = graph[definition?.name];
            try {
                if(!answer) {
                    throw new Error('not available here: ' + definition?.name);
                }
                return { data: await answer(variables) };
            } catch(error) {
                return { data: null, errors: [{ message: String(error?.message ?? error) }] };
            }
        }
    };

    // the desktop client's own addresses, as far as the app knows the answers
    const internal = async (url) => {
        const path = url.replace(/^sp:\/\//, '').split('?')[0];
        const uri = decodeURIComponent(path.match(/spotify:[\w%:]+/)?.[0] ?? '');
        if(path.startsWith('core-playlist/v1/playlist/') && path.endsWith('/metadata')) {
            const playlist = await ask('/playlists/' + idOf(uri));
            return { metadata: { link: uri, name: playlist.name, description: playlist.description, picture: playlist.images?.[0]?.url ?? '', totalLength: playlist.items?.total ?? playlist.tracks?.total } };
        }
        if(path.startsWith('core-playlist/v1/playlist/')) {
            const rows = (await playlistItems(uri)).map((item, index) => ({ ...item, link: item.uri, rowId: item.uid, index, playable: item.isPlayable }));
            return { rows, items: rows };
        }
        if(path.startsWith('core-playlist/v1/rootlist')) {
            const plain = (item) => ({ type: item.type, link: item.uri, name: item.name, rows: item.items?.map(plain) });
            return { rows: host('library.playlists').map(plain) };
        }
        if(path.startsWith('core-collection/unstable/@/list/tracks/')) {
            const artist = path.split('/tracks/artist/')[1];
            const tracks = (await likedTracks()).filter((track) => !artist || track.artists.some((one) => idOf(one.uri) === artist));
            return {
                item: tracks.map((track, index) => ({
                    index, addTime: Date.parse(track.addedAt) / 1000,
                    trackMetadata: { link: track.uri, name: track.name, playable: track.isPlayable, album: { name: track.album.name, link: track.album.uri }, artist: track.artists.map(({ name, uri }) => ({ name, link: uri })) }
                })),
                unfilteredLength: tracks.length
            };
        }
        if(path.startsWith('core-show/v1/shows/')) {
            const id = path.split('/').at(-1);
            const [show, episodes] = await Promise.all([ask('/shows/' + id), whole('/shows/' + id + '/episodes')]);
            return {
                header: { showMetadata: { link: show.uri, name: show.name, publisher: show.publisher, covers: { standardLink: show.images?.[0]?.url } } },
                items: episodes.map((episode) => ({ episodeMetadata: { link: episode.uri, name: episode.name }, episodePlayState: { isPlayable: episode.is_playable !== false } }))
            };
        }
        if(/shutdown/i.test(path)) {
            command('quit');
            return {};
        }
        if(path.startsWith('messages/') || path.startsWith('esperanto/')) {
            return {};
        }
        throw new Error('not available here: ' + url);
    };

    const send = async (method, url, body, headers) => {
        const address = String(url);
        if(address.startsWith(WEB)) {
            if(method !== 'GET') {
                throw new Error('extensions cannot change your Spotify library here');
            }
            return ask(address.slice(WEB.length));
        }
        if(address.startsWith('sp://') || address.startsWith('hm://') || address.startsWith('wg://')) {
            return internal(address);
        }
        const reply = await hostAsync('web.fetch', address, method, headers ?? {}, body === undefined || typeof body === 'string' ? body ?? null : JSON.stringify(body));
        try {
            return JSON.parse(reply.body);
        } catch {
            return reply.body;
        }
    };
    const CosmosAsync = {
        // a refusal is an answer too: only `code` tells it apart
        get: (url, query, headers) => send('GET', withQuery(String(url), query), undefined, headers).catch((error) => {
            const text = String(error?.message ?? error);
            const code = Number(text.match(/\b[45]\d\d\b/)?.[0]);
            if(code) {
                return { code, error: text, message: text };
            }
            throw error;
        }),
        post: (url, body, headers) => send('POST', url, body, headers),
        put: (url, body, headers) => send('PUT', url, body, headers),
        del: (url, body, headers) => send('DELETE', url, body, headers),
        patch: (url, body, headers) => send('PATCH', url, body, headers),
        head: (url, headers) => send('HEAD', url, undefined, headers),
        sub: () => ({ cancel() {} }),
        resolve: (method, url, body, headers) => send(method, url, body, headers)
    };

    class Headers {
        constructor(pairs = {}) {
            this.pairs = {};
            const entries = pairs instanceof Headers ? Object.entries(pairs.pairs) : Array.isArray(pairs) ? pairs : Object.entries(pairs);
            entries.forEach(([name, value]) => this.set(name, value));
        }

        get(name) { return this.pairs[name.toLowerCase()] ?? null; }
        has(name) { return name.toLowerCase() in this.pairs; }
        set(name, value) { this.pairs[name.toLowerCase()] = String(value); }
        append(name, value) { this.set(name, this.has(name) ? this.get(name) + ', ' + value : value); }
        delete(name) { delete this.pairs[name.toLowerCase()]; }
        forEach(callback) { Object.entries(this.pairs).forEach(([name, value]) => callback(value, name, this)); }
        entries() { return Object.entries(this.pairs)[Symbol.iterator](); }
        [Symbol.iterator]() { return this.entries(); }
    }

    class Response {
        constructor(body = '', { status = 200, headers = {} } = {}) {
            Object.assign(this, { body, status, ok: status >= 200 && status < 300, headers: new Headers(headers), statusText: '', redirected: false, type: 'basic' });
        }

        async text() { return this.body; }
        async json() { return JSON.parse(this.body); }
        async arrayBuffer() { return new TextEncoder().encode(this.body).buffer; }
        async blob() { return new Blob([this.body]); }
        clone() { return new Response(this.body, { status: this.status, headers: this.headers }); }
    }

    class Blob {
        constructor(parts = [], { type = '' } = {}) {
            Object.assign(this, { content: parts.map((part) => part?.content ?? String(part)).join(''), type });
        }

        get size() { return this.content.length; }
        async text() { return this.content; }
    }

    const base64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
    Object.assign(globalThis, {
        Headers, Response, Blob, File: Blob,
        Request: class { constructor(url, init) { Object.assign(this, { url }, init); } },
        FileReader: class extends EventTarget {
            readAsText(file) {
                this.result = file?.content ?? '';
                setTimeout(() => this.dispatchEvent(new Event('load')));
            }
        },
        atob: (text) => {
            let [bits, count, plain] = [0, 0, ''];
            for(const letter of String(text).replace(/[=\s]/g, '')) {
                bits = (bits << 6) | base64.indexOf(letter);
                count += 6;
                if(count >= 8) {
                    count -= 8;
                    plain += String.fromCharCode((bits >> count) & 255);
                }
            }
            return plain;
        },
        btoa: (plain) => {
            let text = '';
            for(let i = 0; i < plain.length; i += 3) {
                const bits = (plain.charCodeAt(i) << 16) | ((plain.charCodeAt(i + 1) || 0) << 8) | (plain.charCodeAt(i + 2) || 0);
                text += [18, 12, 6, 0].map((shift, k) => i + k > plain.length ? '=' : base64[(bits >> shift) & 63]).join('');
            }
            return text;
        },
        fetch: async (url, init = {}) => {
            const address = String(url?.url ?? url);
            const method = String(init.method ?? 'GET').toUpperCase();
            const waiting = address.startsWith(WEB)
                ? send(method, address).then((body) => ({ status: 200, body: JSON.stringify(body), headers: { 'content-type': 'application/json' } }), (error) => {
                    const status = Number(String(error?.message ?? error).match(/\b[45]\d\d\b/)?.[0] ?? 403);
                    return { status, body: JSON.stringify({ error: { status, message: String(error?.message ?? error) } }) };
                })
                : hostAsync('web.fetch', address, method, new Headers(init.headers ?? {}).pairs, init.body == null ? null : String(init.body));
            const reply = await waiting.catch((error) => {
                throw new TypeError('Failed to fetch: ' + (error?.message ?? error));
            });
            return new Response(reply.body, reply);
        }
    });
    // a page knows these; there is no sound of their own, nor a second window
    const silence = class extends EventTarget {
        constructor(src = '') { super(); Object.assign(this, { src, volume: 1, currentTime: 0, duration: 0, paused: true }); }
        async play() {}
        pause() {}
        load() {}
        cloneNode() { return new silence(this.src); }
    };
    Object.assign(globalThis, {
        Audio: silence, NodeList: Array, HTMLCollection: Array, DOMRect: Object, ShadowRoot: class {}, DocumentFragment: class {}, Comment: class {},
        Option: function(text, value = text) {
            const option = document.createElement('option');
            option.textContent = text;
            option.value = value;
            option.setAttribute('value', value);
            return option;
        }
    });
    globalThis.navigator.clipboard = { writeText: async (text) => host('clipboard.copy', String(text)), readText: async () => '' };
    globalThis.alert = (text) => host('notify', String(text), false);
    globalThis.open = (url) => { host('page.web', String(url)); return null; };

    // `import('https://…')`, and scripts put in the page by their address
    globalThis.__import = async (url) => {
        if(!/^https:/.test(String(url))) {
            return import(String(url));
        }
        const { body } = await hostAsync('web.script', String(url));
        host('module.keep', String(url), body);
        return import(String(url));
    };
    globalThis.__fast.evaluate = (text) => (0, eval)(text);
    globalThis.__fast.runScript = async (id) => {
        const script = globalThis.__fast.wrap(id);
        try {
            const text = script.src ? (await hostAsync('web.script', script.src)).body : script.textContent;
            globalThis.__fast.evaluate(text);
            script.dispatchEvent(new Event('load'));
        } catch(error) {
            report(error);
            script.dispatchEvent(new Event('error'));
        }
    };

    // the player
    const Player = globalThis.Spicetify.Player;
    const dataOf = () => {
        const now = state();
        return now.data && {
            ...now.data, isPaused: !now.playing, isBuffering: false, duration: now.duration, positionAsOfTimestamp: now.progress, timestamp: Date.now(), shuffle: now.shuffle, smartShuffle: false, repeat: now.repeat,
            speed: 1, index: { page: 0, track: 0 }, sessionId: 'fastspicetify', restrictions: { canToggleShuffle: true, canToggleRepeatContext: true, canToggleRepeatTrack: true, canSeek: true },
            get nextItems() { return queueOf().nextUp; }, get previousItems() { return []; }
        };
    };
    const queueOf = () => {
        const { queued, next } = host('player.queue');
        return { current: state().data?.item ?? null, queued, nextUp: next };
    };
    const contextTrack = (item) => ({ contextTrack: { uri: item.uri, uid: item.uid, metadata: item.metadata }, removed: [], blocked: [], provider: item.provider });
    let waiting = null;
    Object.defineProperty(Player, 'data', { get: dataOf, configurable: true });
    Player.origin = { get _state() { return dataOf(); }, seekTo: (time) => command('seek', time) };
    Player.seek = (place) => {
        const time = Number(place) || 0;
        // between 0 and 1 it is a part of the song, as in Spicetify
        command('seek', time > 0 && time <= 1 && !Number.isInteger(time) ? Math.round(time * state().duration) : Math.max(0, Math.round(time)));
    };
    Object.assign(Player, {
        next: () => {
            // a list handed over with `setQueue` starts with the skip that follows
            const uris = waiting;
            waiting = null;
            uris ? command('playList', uris) : command('next');
        },
        skipForward: (step = 15000) => command('seek', Math.min(state().duration, state().progress + step)),
        skipBack: (step = 15000) => command('seek', Math.max(0, state().progress - step)),
        toggleMute: () => command('toggleMute'),
        setMute: (mute) => { if(mute !== Player.getMute()) command('toggleMute'); },
        setHeart: (heart) => { if(heart !== Player.getHeart()) command('toggleHeart'); },
        increaseVolume: () => Player.setVolume(Player.getVolume() + 0.05),
        decreaseVolume: () => Player.setVolume(Player.getVolume() - 0.05),
        playUri: async (uri, context, options = {}) => command('playUri', String(uri), options?.skipTo?.uri ?? null, options?.seekTo ?? null)
    });

    const emitter = (known) => ({
        addListener: (type, callback) => known.addEventListener(type, callback),
        removeListener: (type, callback) => known.removeEventListener(type, callback),
        on: (type, callback) => known.addEventListener(type, callback),
        off: (type, callback) => known.removeEventListener(type, callback)
    });
    const playerEvents = new EventTarget();
    const volumeEvents = new EventTarget();
    const PlayerAPI = {
        get _state() { return dataOf(); },
        getState: dataOf,
        _events: emitter(playerEvents),
        getEvents: () => emitter(playerEvents),
        getQueue: async () => queueOf(),
        get _queue() {
            return {
                _queueState: queueOf(),
                _state: queueOf(),
                get _queue() { return { nextTracks: queueOf().nextUp.map(contextTrack), prevTracks: [], queueRevision: '1', track: null }; },
                _events: emitter(playerEvents),
                _client: { setQueue: ({ nextTracks }) => { waiting = listOf(nextTracks); } },
                addToQueue: (items) => PlayerAPI.addToQueue(items),
                removeFromQueue: () => { throw new Error('not available here'); }
            };
        },
        updateContext: async () => {},
        addToQueue: async (items) => command('addToQueue', items.map((item) => item.uri)),
        play: async (context, origin, options) => Player.playUri(context.uri, {}, options),
        pause: async () => command('pause'),
        resume: async () => command('play'),
        seekTo: async (time) => command('seek', time),
        skipToNext: async () => Player.next(),
        skipToPrevious: async () => command('back'),
        setShuffle: async (on) => command('setShuffle', on),
        setRepeat: async (mode) => command('setRepeat', mode)
    };
    const listOf = (tracks) => {
        const uris = tracks.map((track) => track.contextTrack?.uri ?? track.uri);
        const end = uris.indexOf('spotify:delimiter');
        return end < 0 ? uris : uris.slice(0, end);
    };

    // going from page to page
    const pages = new EventTarget();
    const placeOf = () => {
        const [pathname, search = ''] = host('page.path').split('?');
        return { pathname, search: search && '?' + search, hash: '', state: {}, key: pathname };
    };
    const go = (path) => {
        const { pathname, search } = typeof path === 'object' ? path : { pathname: String(path) };
        const plain = String(pathname).startsWith('/') ? pathname : '/' + pathname;
        host('page.open', plain + (search ?? ''));
    };
    const History = {
        get location() { return placeOf(); },
        get entries() { return [placeOf()]; },
        get length() { return 1; },
        index: 0,
        push: go,
        replace: go,
        goBack: () => command('pageBack'),
        goForward: () => command('pageForward'),
        canGoBack: () => true,
        listen: (callback) => {
            const heard = () => callback(placeOf(), 'PUSH');
            pages.addEventListener('page', heard);
            return () => pages.removeEventListener('page', heard);
        }
    };

    const playlists = () => {
        const dated = (item) => ({ ...item, addedAt: new Date(0), items: item.items?.map(dated) });
        return { items: host('library.playlists').map(dated) };
    };
    const flat = (items) => items.flatMap((item) => item.type === 'folder' ? flat(item.items) : [item]);
    const refuse = async () => { throw new Error('extensions cannot change your playlists here'); };
    const silent = { getEvents: () => emitter(new EventTarget()), _events: emitter(new EventTarget()) };
    const Platform = {
        PlayerAPI,
        PlaybackAPI: {
            get _volume() { return state().volume; },
            _isAvailable: true,
            _events: emitter(volumeEvents),
            getEvents: () => emitter(volumeEvents),
            getVolume: async () => state().volume,
            setVolume: async (level) => command('setVolume', level),
            raiseVolume: async () => Player.increaseVolume(),
            lowerVolume: async () => Player.decreaseVolume()
        },
        History,
        ClipboardAPI: { copy: async (text) => host('clipboard.copy', typeof text === 'string' ? text : JSON.stringify(text)), paste: async () => '' },
        PlaylistAPI: {
            ...silent,
            getContents: async (uri) => {
                const items = await playlistItems(uri);
                return { items, totalLength: items.length, limit: items.length, offset: 0 };
            },
            getMetadata: async (uri) => {
                const known = flat(playlists().items).find((item) => item.uri === uri);
                if(known) {
                    return known;
                }
                const playlist = await ask('/playlists/' + idOf(uri));
                return { uri, type: 'playlist', name: playlist.name, description: playlist.description, images: playlist.images ?? [], owner: { displayName: playlist.owner?.display_name, uri: playlist.owner?.uri }, totalLength: playlist.items?.total ?? playlist.tracks?.total };
            },
            getPlaylist: async (uri) => ({ metadata: await Platform.PlaylistAPI.getMetadata(uri), contents: await Platform.PlaylistAPI.getContents(uri) }),
            add: refuse, remove: refuse, move: refuse, applyModification: refuse, setAttributes: refuse
        },
        LibraryAPI: {
            ...silent,
            getTracks: async () => {
                const items = await likedTracks();
                return { items, totalLength: items.length, unfilteredTotalLength: items.length };
            },
            getContents: async () => playlists(),
            contains: async (...uris) => hostAsync('library.contains', uris.flat()),
            add: async ({ uris }) => command('save', uris, true),
            remove: async ({ uris }) => command('save', uris, false)
        },
        RootlistAPI: { ...silent, getContents: async () => playlists(), add: refuse, remove: refuse, createPlaylist: refuse, createFolder: refuse },
        LocalFilesAPI: { ...silent, getTracks: async () => host('library.local') },
        UserAPI: { getUser: async () => host('account.user'), _product_state: undefined },
        ProductStateAPI: { getValues: async () => ({ country: host('account.user').country, catalogue: 'premium', product: 'premium' }), productStateApi: undefined },
        AuthorizationAPI: { getState: () => ({ token: { accessToken: 'held-by-the-app' }, isAuthorized: true }), _state: { token: { accessToken: 'held-by-the-app' } } },
        Session: { accessToken: 'held-by-the-app' },
        Translations: { 'queue.added-to-queue': 'Added to queue' },
        ConnectAPI: { ...silent, state: { connectionStatus: 'connected', activeDevice: null, devices: [] }, getState: () => ({ activeDevice: null, devices: [] }) },
        SocialConnectAPI: undefined,
        LocalStorageAPI: { getItem: (key) => { try { return JSON.parse(localStorage.getItem(key)); } catch { return null; } }, setItem: (key, value) => localStorage.setItem(key, JSON.stringify(value)), clearItem: (key) => localStorage.removeItem(key) },
        version: host('app.version'),
        PlatformData: globalThis.Spicetify.Platform.PlatformData,
        operatingSystem: 'Windows'
    };

    // menus: the app draws them, and asks for what is in them each time one opens
    let nextItem = 1;
    const everyItem = new Map();
    const inProfile = new Set();
    const inContext = new Set();
    const changedMenu = () => host('ui.changed');
    const described = (item, keep = () => true) => {
        if(!keep(item)) {
            return null;
        }
        return {
            id: item.id, name: wordsOf(item.name ?? ''), icon: iconOf(item.icon ?? item.leadingIcon), disabled: Boolean(item.disabled), checked: item.isEnabled === undefined ? null : Boolean(item.isEnabled),
            children: item.items ? [...item.items].map((child) => described(child, keep)).filter(Boolean) : null
        };
    };
    class Entry {
        constructor(place, fields) {
            Object.assign(this, fields, { id: nextItem++ });
            Object.defineProperty(this, 'place', { value: place });
            everyItem.set(this.id, this);
        }

        register() { this.place.add(this); changedMenu(); }
        deregister() { this.place.delete(this); changedMenu(); }
        setState(state) { this.isEnabled = Boolean(state); changedMenu(); }
        setName(name) { this.name = name; changedMenu(); }
        setIcon(icon) { this.icon = icon; changedMenu(); }
        get children() { return this.name; }
        set children(name) { this.setName(name); }
        addItem(item) { this.items.add(item); changedMenu(); }
        removeItem(item) { this.items.delete(item); changedMenu(); }
    }
    const always = () => true;
    const Menu = {
        Item: class extends Entry {
            constructor(name, isEnabled, onClick, icon) { super(inProfile, { name, isEnabled: Boolean(isEnabled), onClick, icon }); }
        },
        SubMenu: class extends Entry {
            constructor(name, items, icon) { super(inProfile, { name, items: new Set(items), icon }); }
        }
    };
    const ContextMenu = {
        Item: class extends Entry {
            constructor(name, onClick, shouldAdd = always, icon, trailingIcon, disabled = false) { super(inContext, { name, onClick, shouldAdd, icon, trailingIcon, disabled }); }
        },
        SubMenu: class extends Entry {
            constructor(name, items, shouldAdd = always, disabled = false, icon) { super(inContext, { name, items: new Set(items), shouldAdd, disabled, icon }); }
        }
    };
    ContextMenu.Item.iconList = Object.keys(icons);

    // buttons: real ones in the page, so scripts can find them, that the app draws in its own places
    const buttons = new Set();
    class Button {
        #label;
        #icon;
        #disabled;
        #active;

        constructor(place, parent, label, icon, onClick, disabled, active, register) {
            Object.assign(this, { place, onClick });
            this.parent = parent;
            this.button = document.createElement('button');
            this.element = this.button;
            this.button.className = place === 'top' ? 'main-globalNav-link-icon main-topBar-button' : place === 'widget' ? 'main-addButton-button control-button control-button-heart' : 'main-genericButton-button';
            this.button.addEventListener('click', () => this.disabled || this.onClick?.(this));
            this.tippy = Tippy(this.button, { ...TippyProps });
            Object.assign(this, { label, icon, disabled, active });
            if(register) {
                this.register();
            }
        }

        get label() { return this.#label; }
        set label(label) { this.#label = label; this.button.setAttribute('aria-label', strip(label)); this.tippy.setContent(strip(label)); changedMenu(); }
        get icon() { return this.#icon; }
        set icon(icon) { this.#icon = icon; this.button.innerHTML = iconOf(icon); changedMenu(); }
        get disabled() { return this.#disabled; }
        set disabled(disabled) { this.#disabled = Boolean(disabled); this.button.disabled = this.#disabled; changedMenu(); }
        get active() { return this.#active; }
        set active(active) { this.#active = Boolean(active); this.button.classList.toggle('main-genericButton-buttonActive', this.#active); changedMenu(); }

        register() {
            document.querySelector(this.parent)?.append(this.element);
            buttons.add(this);
            changedMenu();
        }

        deregister() {
            this.element.remove();
            buttons.delete(this);
            changedMenu();
        }
    }

    const TippyProps = { delay: [200, 0], animation: true, render: () => {}, onShow() {}, onMount() {}, onHide() {} };
    const tip = (element, props = {}) => {
        const instance = {
            props: { ...props },
            reference: element,
            popper: document.createElement('div'),
            popperInstance: { update() {} },
            state: { isVisible: false, isEnabled: true },
            setProps: (next) => {
                Object.assign(instance.props, next);
                const content = instance.props.content ?? element.getAttribute('data-tippy-content');
                content == null ? element.removeAttribute('data-tip') : element.setAttribute('data-tip', content?.textContent ?? strip(content));
            },
            setContent: (content) => instance.setProps({ content }),
            show() {}, hide() {}, enable() {}, disable() {}, unmount() {},
            destroy: () => element.removeAttribute('data-tip')
        };
        instance.setProps({});
        Object.defineProperty(element, '_tippy', { value: instance, configurable: true });
        return instance;
    };
    const Tippy = (target, props) => {
        const targets = typeof target === 'string' ? document.querySelectorAll(target) : target;
        return Array.isArray(targets) ? targets.map((element) => tip(element, props)) : tip(targets, props);
    };

    // popups, in the shape Spicetify gives them so extensions' own rules fit
    const modal = document.createElement('generic-modal');
    let shown = null;
    const PopupModal = Object.assign(modal, {
        display({ title, content, isLarge = false }) {
            this.hide();
            const box = isLarge ? 'main-embedWidgetGenerator-container' : 'main-trackCreditsModal-container';
            this.innerHTML = '<div class="GenericModal__overlay"><div class="GenericModal" role="dialog" tabindex="-1"><div class="' + box + '"><div class="main-trackCreditsModal-header">'
                + '<h1 class="main-type-alto" as="h1"></h1><button aria-label="Close" class="main-trackCreditsModal-closeBtn">' + iconOf('x') + '</button></div><div class="main-trackCreditsModal-mainSection">'
                + '<main class="main-trackCreditsModal-originalCredits"></main></div></div></div></div>';
            this.querySelector('h1').textContent = strip(title);
            this.querySelector('.main-trackCreditsModal-closeBtn').onclick = () => this.hide();
            const overlay = this.querySelector('.GenericModal__overlay');
            overlay.onclick = (event) => event.target === overlay && this.hide();
            const place = this.querySelector('main');
            if(isElement(content)) {
                preactCompat.render(content, place);
                shown = place;
            } else if(typeof content === 'string') {
                place.innerHTML = content;
            } else if(content) {
                place.append(content);
            }
            document.body.append(this);
        },
        hide() {
            if(shown) {
                preactCompat.unmountComponentAtNode(shown);
                shown = null;
            }
            this.remove();
        }
    });

    // shortcuts, as Mousetrap reads them
    const shifted = { '~': '`', '!': '1', '@': '2', '#': '3', '$': '4', '%': '5', '^': '6', '&': '7', '*': '8', '(': '9', ')': '0', '_': '-', '+': '=', ':': ';', '"': '\'', '<': ',', '>': '.', '?': '/', '|': '\\' };
    const sameKey = { option: 'alt', command: 'meta', return: 'enter', escape: 'esc', mod: 'ctrl', control: 'ctrl', spacebar: 'space', delete: 'del', insert: 'ins' };
    const nameOf = (key) => {
        const plain = String(key).toLowerCase();
        return { ' ': 'space', escape: 'esc', delete: 'del', insert: 'ins', arrowleft: 'left', arrowright: 'right', arrowup: 'up', arrowdown: 'down' }[plain] ?? plain;
    };
    const comboOf = (text) => {
        const keys = text === '+' ? ['+'] : text.toLowerCase().replace(/\+{2}/g, '+plus').split('+').map((key) => key === 'plus' ? '+' : sameKey[key] ?? key);
        const held = ['ctrl', 'alt', 'shift', 'meta'].filter((name) => keys.includes(name));
        const key = keys.find((name) => !held.includes(name)) ?? held.at(-1);
        return { key, held: held.filter((name) => name !== key), named: key?.length > 1 };
    };
    const traps = [];
    class Mousetrap {
        constructor(target) {
            if(!new.target) {
                return new Mousetrap(target);
            }
            Object.assign(this, { target: target ?? document, bound: new Map(), typed: new Map() });
            traps.push(this);
        }

        bind(keys, callback, action) {
            for(const keyText of [keys].flat()) {
                const text = String(keyText);
                const steps = text.split(' ').filter(Boolean).map(comboOf);
                this.bound.set(text + '|' + (action ?? ''), { text, steps: steps.length ? steps : [comboOf('space')], callback, action });
            }
            host('listen', 'key');
            return this;
        }

        unbind(keys, action) {
            [keys].flat().forEach((text) => this.bound.delete(text + '|' + (action ?? '')));
            return this;
        }

        trigger(text) { [...this.bound.values()].filter((one) => one.text === text).forEach((one) => one.callback({}, text)); return this; }
        reset() { this.bound.clear(); return this; }
        stopCallback(event, element) { return Boolean(element?.matches?.('input, select, textarea, [contenteditable="true"]')); }

        // answers whether a shortcut took the key
        hear(event) {
            let took = false;
            const name = nameOf(event.key);
            const held = ['ctrl', 'alt', 'shift', 'meta'].filter((key) => event[key + 'Key']);
            for(const [id, one] of [...this.bound]) {
                const at = this.typed.get(id) ?? 0;
                const step = one.steps[at];
                const wanted = one.action === 'keyup' ? 'keyup' : 'keydown';
                if(event.type !== wanted) {
                    continue;
                }
                // `?` is typed with shift held, `shift+/` says so itself
                const same = (keys) => keys.join() === step.held.join();
                const matches = (step.key === name && same(name in shifted ? held.filter((key) => key !== 'shift') : held)) || (step.key === shifted[name] && same(held));
                if(!matches) {
                    if(!['ctrl', 'control', 'alt', 'shift', 'meta'].includes(name)) {
                        this.typed.delete(id);
                    }
                    continue;
                }
                if(at + 1 < one.steps.length) {
                    this.typed.set(id, at + 1);
                    clearTimeout(this.forget);
                    this.forget = setTimeout(() => this.typed.clear(), 1000);
                    continue;
                }
                this.typed.delete(id);
                if(this.stopCallback(event, event.target, one.text)) {
                    continue;
                }
                took = true;
                try {
                    if(one.callback(event, one.text) === false) {
                        event.preventDefault();
                        event.stopPropagation();
                    }
                } catch(error) {
                    report(error);
                }
            }
            return took;
        }
    }
    const shared = new Mousetrap(document);
    const SharedMousetrap = function(target) { return new Mousetrap(target); };
    for(const name of ['bind', 'unbind', 'trigger', 'reset']) {
        SharedMousetrap[name] = (...args) => shared[name](...args);
    }
    SharedMousetrap.prototype = Mousetrap.prototype;
    SharedMousetrap.addKeycodes = () => {};

    const KEYS = {
        BACKSPACE: 'backspace', TAB: 'tab', ENTER: 'enter', SHIFT: 'shift', CTRL: 'ctrl', ALT: 'alt', CAPS: 'capslock', ESCAPE: 'esc', SPACE: 'space', PAGE_UP: 'pageup', PAGE_DOWN: 'pagedown', END: 'end', HOME: 'home',
        ARROW_LEFT: 'left', ARROW_UP: 'up', ARROW_RIGHT: 'right', ARROW_DOWN: 'down', INSERT: 'ins', DELETE: 'del', SEMICOLON: ';', EQUALS: '=', COMMA: ',', DASH: '-', PERIOD: '.', FORWARD_SLASH: '/', GRAVE_ACCENT: '`',
        OPEN_BRACKET: '[', BACK_SLASH: '\\', CLOSE_BRACKET: ']', SINGLE_QUOTE: '\''
    };
    [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789'].forEach((key) => { KEYS[key] = key.toLowerCase(); });
    Array.from({ length: 12 }, (none, i) => 'F' + (i + 1)).forEach((key) => { KEYS[key] = key.toLowerCase(); });
    const shortcut = (keys) => typeof keys === 'string' ? keys : [keys.ctrl && 'ctrl', keys.alt && 'alt', keys.shift && 'shift', keys.meta && 'meta', keys.key].filter(Boolean).join('+');
    const register = (keys, callback) => shared.bind(shortcut(keys), callback);
    const Keyboard = {
        KEYS, registerShortcut: register, registerIsolatedShortcut: register, registerImportantShortcut: register,
        _deregisterShortcut: (keys) => shared.unbind(shortcut(keys)),
        deregisterImportantShortcut: (keys) => shared.unbind(shortcut(keys)),
        changeShortcut: (old, next) => {
            const known = shared.bound.get(shortcut(old) + '|');
            shared.unbind(shortcut(old));
            known && register(next, known.callback);
        }
    };

    // Spotify's own React parts that extensions put in their panels
    const h = preact.h;
    document.querySelector('.main-actionButtons')?.classList.add('main-globalNav-navRight');
    const through = ({ children }) => children ?? null;
    const drawn = (icon) => typeof icon === 'string' ? h('span', { dangerouslySetInnerHTML: { __html: iconOf(icon) } }) : icon ?? null;
    const MenuItem = ({ children, onClick, disabled, icon, leadingIcon, trailingIcon, divider, ...rest }) => h('li', { role: 'presentation', class: 'main-contextMenu-menuItem' },
        divider && divider !== 'after' ? h('hr') : null,
        h('button', { ...rest, class: 'main-contextMenu-menuItemButton', role: rest.role ?? 'menuitem', disabled, onClick }, drawn(leadingIcon ?? icon), h('span', { class: 'ellipsis-one-line' }, children), drawn(trailingIcon)),
        divider === 'after' ? h('hr') : null);
    const styled = (tag, name) => ({ children, className = '', iconLeading, ...rest }) => h(tag, { ...rest, class: name + ' ' + className }, children);
    const ConfirmDialog = ({ isOpen, titleText, descriptionText, confirmText = 'OK', cancelText = 'Cancel', onConfirm, onClose, onOutside }) => isOpen === false ? null : h('div', { class: 'GenericModal__overlay', onClick: onOutside ?? onClose },
        h('div', { class: 'main-trackCreditsModal-container', style: { padding: 32, gap: 16 }, onClick: (event) => event.stopPropagation() }, h('h1', { class: 'main-type-alto', style: { margin: 0 } }, titleText), h('div', null, descriptionText),
            h('div', { style: { display: 'flex', gap: 8, justifyContent: 'flex-end' } }, h('button', { class: 'main-buttons-button main-button-secondary', onClick: onClose }, cancelText), h('button', { class: 'main-buttons-button main-button-primary', onClick: onConfirm }, confirmText))));
    const ReactComponent = {
        MenuItem, ConfirmDialog,
        Menu: ({ children }) => h('ul', { class: 'main-contextMenu-menu', role: 'menu' }, children),
        MenuSubMenuItem: ({ displayText, children }) => h('li', null, h('div', null, displayText), children),
        ContextMenu: through, RightClickMenu: through, RemoteConfigProvider: through, PanelContent: through, PanelHeader: through, PanelSkeleton: through, IconComponent: ({ dangerouslySetInnerHTML, ...rest }) => h('svg', { viewBox: '0 0 16 16', width: 16, height: 16, fill: 'currentColor', dangerouslySetInnerHTML, ...rest }),
        TooltipWrapper: ({ label, children }) => preactCompat.isValidElement(children) ? preactCompat.cloneElement(children, { 'data-tip': wordsOf(label) }) : children ?? null,
        TextComponent: styled('span', 'main-type-mesto'),
        ButtonPrimary: styled('button', 'main-buttons-button main-button-primary'),
        ButtonSecondary: styled('button', 'main-buttons-button main-button-secondary'),
        ButtonTertiary: styled('button', 'main-buttons-button'),
        Slider: ({ value = 0, max = 1, step = 0.01, onDragMove, onDragEnd }) => h('input', { type: 'range', min: 0, max, step, value, onInput: (event) => onDragMove?.(Number(event.target.value)), onChange: (event) => onDragEnd?.(Number(event.target.value)) }),
        Toggle: ({ id, value, onSelected, disabled }) => h('input', { id, type: 'checkbox', checked: value, disabled, onChange: (event) => onSelected?.(event.target.checked) })
    };

    globalThis.Mousetrap = SharedMousetrap;
    const Spicetify = globalThis.Spicetify;
    Object.assign(Spicetify, {
        React, ReactDOM, ReactComponent, Platform, URI, GraphQL, CosmosAsync, Menu, ContextMenu, PopupModal, Tippy, TippyProps, Keyboard, SVGIcons: icons, Mousetrap: SharedMousetrap,
        ReactJSX: { jsx: (type, props, key) => h(type, key === undefined ? props : { ...props, key }), jsxs: (type, props, key) => h(type, key === undefined ? props : { ...props, key }), Fragment: preact.Fragment },
        ReactDOMServer: { renderToString: toHtml, renderToStaticMarkup: toHtml },
        Topbar: {
            Button: class extends Button {
                constructor(label, icon, onClick, disabled = false) {
                    super('top', '.main-globalNav-historyButtonsContainer', label, icon, onClick, disabled, false, false);
                    // the button stands in a box of its own here, and scripts look for it inside
                    this.element = document.createElement('div');
                    this.element.className = 'spicetify-topbar-button';
                    this.element.append(this.button);
                    this.register();
                }
            }
        },
        Playbar: {
            Button: class extends Button {
                constructor(label, icon, onClick, disabled = false, active = false, registerOnCreate = true) { super('bar', '.main-nowPlayingBar-extraControls', label, icon, onClick, disabled, active, registerOnCreate); }
            },
            Widget: class extends Button {
                constructor(label, icon, onClick, disabled = false, active = false, registerOnCreate = true) { super('widget', '.main-nowPlayingWidget-nowPlaying', label, icon, onClick, disabled, active, registerOnCreate); }
            }
        },
        LocalStorage: { ...Spicetify.LocalStorage, clear: () => localStorage.clear() },
        Queue: {
            get track() { return state().data ? contextTrack(state().data.item) : null; },
            get nextTracks() { const { queued, nextUp } = queueOf(); return [...queued, ...nextUp].map(contextTrack); },
            prevTracks: [], queueRevision: '1'
        },
        addToQueue: async (items) => command('addToQueue', items.map((item) => item.uri)),
        removeFromQueue: refuse,
        showNotification: (message, isError = false) => host('notify', wordsOf(message), Boolean(isError)),
        Snackbar: { enqueueSnackbar: (message) => host('notify', wordsOf(message), false), closeSnackbar() {} },
        Locale: {
            _locale: host('app.locale'), _dictionary: {}, getLocale: () => host('app.locale'), getSmartlingLocale: () => host('app.locale'), getUrlLocale: () => host('app.locale'), getSeparator: () => ', ', get: (key) => key,
            formatDate: (date, options) => new Date(date).toLocaleDateString('en', options), formatNumber: String, formatNumberCompact: String, formatRelativeTime: (date) => new Date(date).toDateString()
        },
        // its own tools for testing and for changing Spotify's insides have nothing to work on here
        getAudioData: async () => { throw new Error('not available here'); },
        colorExtractor: async (uri) => {
            const found = await hostAsync('color.extract', uri);
            return { undefined: found.VIBRANT, VIBRANT: found.VIBRANT, DESATURATED: found.VIBRANT, LIGHT_VIBRANT: found.VIBRANT, PROMINENT: found.VIBRANT, DARK_VIBRANT: found.VIBRANT, VIBRANT_NON_ALARMING: found.VIBRANT };
        }
    });

    const heardPlayer = globalThis.__fast.playerEvent;
    Object.assign(globalThis.__fast, {
        playerEvent(type) {
            heardPlayer(type);
            if(type !== 'onprogress') {
                playerEvents.dispatchEvent(new Event('update', { data: dataOf() }));
            }
        },
        queueChanged() { playerEvents.dispatchEvent(new Event('queue_update', { data: queueOf() })); },
        volumeChanged() { volumeEvents.dispatchEvent(new Event('volume', { data: { volume: state().volume } })); },
        pageChanged() { pages.dispatchEvent(new Event('page')); },

        // what the app draws in its own menus and bars
        profileMenu: () => JSON.stringify([...inProfile].map((item) => described(item))),
        contextMenu: (question) => {
            const { uris, uids, context } = JSON.parse(question);
            const keep = (item) => {
                try {
                    return Boolean((item.shouldAdd ?? always)(uris, uids ?? undefined, context ?? undefined));
                } catch(error) {
                    report(error);
                    return false;
                }
            };
            return JSON.stringify([...inContext].map((item) => described(item, keep)).filter((item) => item && (!item.children || item.children.length)));
        },
        menuClick: (id, question) => {
            const item = everyItem.get(id);
            const { uris, uids, context } = JSON.parse(question);
            const inMenu = inProfile.has(item) || [...inProfile].some((menu) => menu.items?.has(item));
            const answer = inMenu ? item?.onClick?.(item) : item?.onClick?.(uris, uids ?? undefined, context ?? undefined);
            answer?.catch?.(report);
        },
        buttons: () => {
            const known = [...buttons].map((button) => ({
                place: button.place, node: button.button.hostId, label: strip(button.label), icon: button.button.innerHTML, disabled: button.disabled, active: Boolean(button.active)
            }));
            // and those it put in the bars by itself
            const places = { bar: '.main-nowPlayingBar-right button', top: '.main-actionButtons button, .main-globalNav-historyButtonsContainer button, .main-topBar-topbarContentRight button', widget: '.main-nowPlayingWidget-nowPlaying button' };
            for(const [place, selector] of Object.entries(places)) {
                for(const button of document.querySelectorAll(selector)) {
                    const own = host('node.added', button.hostId) && !known.some((one) => one.node === button.hostId);
                    if(own && button.querySelector('svg') && getComputedStyle(button).display !== 'none') {
                        const label = button.getAttribute('data-tip') ?? button.ariaLabel ?? button.title;
                        known.push({ place, node: button.hostId, label: strip(label), icon: button.innerHTML, disabled: button.disabled, active: false });
                    }
                }
            }
            return JSON.stringify(known);
        },
        // answers whether anything took the key, so the app leaves it alone
        key: (type, id, init) => {
            const target = globalThis.__fast.wrap(id) ?? document.body;
            const event = new Event(type, { bubbles: true, ...JSON.parse(init), target });
            if(type === 'keydown' && event.key === 'Escape' && modal.isConnected) {
                modal.hide();
                return true;
            }
            target.dispatchEvent(event);
            if(event.stopped) {
                return true;
            }
            const took = traps.filter((trap) => trap.target === document || trap.target === globalThis || trap.target?.contains?.(target)).map((trap) => trap.hear(event));
            return event.defaultPrevented || took.includes(true);
        }
    });
})();
