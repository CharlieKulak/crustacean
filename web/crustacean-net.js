// Crustacean's network, storage and file picking for the browser build
// (the Rust side is src/net.rs). Results are queued as JSON events that the game
// collects every frame.
"use strict";
(function () {
    const events = [];
    const sockets = {};
    let nextId = 1;
    const enc = new TextEncoder();
    const dec = new TextDecoder();
    const SETTINGS_KEY = "crustacean-settings";
    const OLD_SETTINGS_KEY = "opensnake-rs-settings"; // (from before Crustacean had its name)

    function str(ptr, len) {
        return len ? dec.decode(new Uint8Array(wasm_memory.buffer, ptr, len)) : "";
    }
    // A string handed to the game: it asks for the length, makes room, then takes it.
    let pending = null;
    function offer(text) {
        pending = enc.encode(text);
        return pending.length;
    }
    function take(ptr) {
        new Uint8Array(wasm_memory.buffer, ptr, pending.length).set(pending);
        pending = null;
    }
    function push(ev) {
        events.push(JSON.stringify(ev));
    }

    function os_http(mp, ml, up, ul, bp, bl, tp, tl) {
        const id = nextId++;
        const method = str(mp, ml), url = str(up, ul), body = str(bp, bl), token = str(tp, tl);
        const headers = {};
        if (token) headers["Authorization"] = "Bearer " + token;
        const hasBody = method === "POST" || method === "PUT";
        if (hasBody) headers["Content-Type"] = "application/json";
        fetch(url, { method, headers, body: hasBody ? (body || "{}") : undefined, cache: "no-store" })
            .then(r => r.text().then(text => push({ k: "http", id, status: r.status, body: text })))
            .catch(() => push({ k: "http", id, status: 0, body: "{\"error\":\"Couldn't reach the server.\"}" }));
        return id;
    }

    function os_ws_open(up, ul) {
        const id = nextId++;
        let ws;
        try {
            ws = new WebSocket(str(up, ul));
        } catch (e) {
            push({ k: "closed", id });
            return id;
        }
        sockets[id] = ws;
        ws.onopen = () => push({ k: "open", id });
        ws.onmessage = m => { if (typeof m.data === "string") push({ k: "msg", id, text: m.data }); };
        ws.onclose = () => { delete sockets[id]; push({ k: "closed", id }); };
        return id;
    }

    function os_ws_send(id, tp, tl) {
        const ws = sockets[id];
        if (ws && ws.readyState === 1) ws.send(str(tp, tl));
    }

    function os_ws_close(id) {
        const ws = sockets[id];
        if (ws) ws.close();
    }

    function os_event_len() {
        return events.length ? offer(events.shift()) : -1;
    }

    function os_storage_len() {
        let v = null;
        try {
            v = window.localStorage.getItem(SETTINGS_KEY);
            if (v === null) v = window.localStorage.getItem(OLD_SETTINGS_KEY); // (keeps your login)
        } catch (e) { }
        return v === null ? -1 : offer(v);
    }

    function os_storage_set(vp, vl) {
        try { window.localStorage.setItem(SETTINGS_KEY, str(vp, vl)); } catch (e) { }
    }

    // A profile picture: pick a file, shrink it to a 256 x 256 PNG, hand it over.
    function os_pick_image() {
        const input = document.createElement("input");
        input.type = "file";
        input.accept = "image/*";
        input.onchange = () => {
            const file = input.files && input.files[0];
            if (!file) return;
            const img = new Image();
            img.onload = () => {
                const side = 256, c = document.createElement("canvas");
                c.width = c.height = side;
                const s = Math.min(img.width, img.height);
                c.getContext("2d").drawImage(img, (img.width - s) / 2, (img.height - s) / 2, s, s, 0, 0, side, side);
                const data = c.toDataURL("image/png").split(",")[1];
                push({ k: "picked", data });
                URL.revokeObjectURL(img.src);
            };
            img.src = URL.createObjectURL(file);
        };
        input.click();
    }

    // A Studio sprite PNG: pick a file, fit inside 64x64 keeping transparency, hand it over.
    function os_pick_sprite() {
        const input = document.createElement("input");
        input.type = "file";
        input.accept = "image/png,image/*";
        input.onchange = () => {
            const file = input.files && input.files[0];
            if (!file) return;
            const stem = (file.name || "sprite").replace(/\.[^.]+$/, "").slice(0, 24);
            const img = new Image();
            img.onload = () => {
                const maxSide = 64;
                const scale = Math.min(1, maxSide / Math.max(img.width, img.height, 1));
                const w = Math.max(1, Math.round(img.width * scale));
                const h = Math.max(1, Math.round(img.height * scale));
                const c = document.createElement("canvas");
                c.width = w;
                c.height = h;
                const ctx = c.getContext("2d");
                ctx.imageSmoothingEnabled = false;
                ctx.drawImage(img, 0, 0, w, h);
                const data = c.toDataURL("image/png").split(",")[1];
                push({ k: "sprite_picked", name: stem, data });
                URL.revokeObjectURL(img.src);
            };
            img.src = URL.createObjectURL(file);
        };
        input.click();
    }

    let synthCtx = null;
    function os_play_synth(pp, pl) {
        try {
            const patch = JSON.parse(str(pp, pl));
            if (!synthCtx) synthCtx = new (window.AudioContext || window.webkitAudioContext)();
            const ctx = synthCtx;
            const base = ctx.currentTime;
            const waveMap = { sine: "sine", square: "square", triangle: "triangle", saw: "sawtooth" };
            for (const n of (patch.notes || [])) {
                const start = base + (Number(n.delay) || 0);
                const dur = Math.max(0.02, Number(n.dur) || 0.1);
                const gain = ctx.createGain();
                gain.connect(ctx.destination);
                const g = Math.max(0.01, Math.min(0.4, (Number(n.gain) || 0.25) * 0.45));
                gain.gain.setValueAtTime(g, start);
                gain.gain.exponentialRampToValueAtTime(0.001, start + dur);
                if (patch.wave === "noise") {
                    const buf = ctx.createBuffer(1, Math.floor(ctx.sampleRate * dur), ctx.sampleRate);
                    const data = buf.getChannelData(0);
                    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
                    const src = ctx.createBufferSource();
                    src.buffer = buf;
                    src.connect(gain);
                    src.start(start);
                } else {
                    const osc = ctx.createOscillator();
                    osc.type = waveMap[patch.wave] || "square";
                    const f0 = Math.max(40, Number(n.freq) || 440);
                    const f1 = Math.max(40, f0 + (Number(n.slide) || 0));
                    osc.frequency.setValueAtTime(f0, start);
                    if (f1 !== f0) osc.frequency.linearRampToValueAtTime(f1, start + dur);
                    osc.connect(gain);
                    osc.start(start);
                    osc.stop(start + dur + 0.01);
                }
            }
        } catch (e) { }
    }

    function os_origin_len() {
        return offer(window.location.origin);
    }

    function os_set_title(tp, tl) {
        document.title = str(tp, tl);
    }

    function os_open_url(up, ul) {
        try {
            window.open(str(up, ul), "_blank", "noopener");
        } catch (e) { }
    }

    function os_now() {
        return Date.now();
    }

    // One game at a time: the first tab holds a lease in localStorage, renewed every
    // second; other tabs see it's taken and wait (taking it over once it lapses).
    const INSTANCE_KEY = "opensnake-instance";
    const instanceId = Math.random().toString(36).slice(2) + Date.now().toString(36);
    let otherInstance = false;
    function instanceTick() {
        try {
            const now = Date.now();
            const cur = JSON.parse(window.localStorage.getItem(INSTANCE_KEY) || "null");
            if (!cur || cur.id === instanceId || now - cur.t > 3500) {
                window.localStorage.setItem(INSTANCE_KEY, JSON.stringify({ id: instanceId, t: now }));
                otherInstance = false;
            } else {
                otherInstance = true;
            }
        } catch (e) {
            otherInstance = false; // (no storage: nothing to check against)
        }
    }
    instanceTick();
    setInterval(instanceTick, 1000);
    window.addEventListener("pagehide", () => {
        try {
            const cur = JSON.parse(window.localStorage.getItem(INSTANCE_KEY) || "null");
            if (cur && cur.id === instanceId) window.localStorage.removeItem(INSTANCE_KEY);
        } catch (e) { }
    });
    function os_other_instance() {
        return otherInstance ? 1 : 0;
    }

    miniquad_add_plugin({
        register_plugin: function (importObject) {
            Object.assign(importObject.env, {
                os_http, os_ws_open, os_ws_send, os_ws_close,
                os_event_len, os_event_take: take,
                os_storage_len, os_storage_take: take, os_storage_set,
                os_pick_image, os_pick_sprite, os_play_synth, os_origin_len, os_origin_take: take, os_set_title, os_open_url, os_now, os_other_instance,
            });
        },
        name: "crustacean_net",
        version: 1,
    });
})();
