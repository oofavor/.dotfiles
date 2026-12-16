.pragma library

var numbers = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

function plain(text) {
    return String(text || "")
        .replace(/<br\s*\/?>/gi, " ")
        .replace(/<\/?[a-zA-Z][a-zA-Z0-9]*(\s[^<>]*)?\/?>/g, "")
        .replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, "\"")
        .replace(/&#39;|&apos;/g, "'").replace(/&nbsp;/g, " ").replace(/&amp;/g, "&")
        .replace(/\s+/g, " ")
        .trim();
}

function escaped(text) {
    return String(text || "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

function styled(text) {
    return String(text || "")
        .replace(/<br\s*\/?>/gi, " ")
        .replace(/<(\/?)([biu])\s*>/gi, "\u0001$1$2\u0002")
        .replace(/<\/?[a-zA-Z][a-zA-Z0-9]*(\s[^<>]*)?\/?>/g, "")
        .replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/\u0001/g, "<").replace(/\u0002/g, ">")
        .replace(/\s+/g, " ")
        .trim();
}

function count(n) { return numbers[n] || String(n); }

var prettyNames = {
    "com.t3tools.t3code": "T3 Code",
    "t3code": "T3 Code",
    "com.mitchellh.ghostty": "Ghostty",
    "ghostty": "Ghostty",
    "zen-twilight": "Zen",
    "zen": "Zen",
    "zen browser": "Zen",
    "zen-browser": "Zen",
    "zen twilight": "Zen",
    "org.telegram.desktop": "Telegram",
    "telegramdesktop": "Telegram",
    "vesktop": "Discord",
    "discord": "Discord",
    "throne": "Throne",
    "md.obsidian.obsidian": "Obsidian",
    "obsidian": "Obsidian",
    "chromium-browser": "Chromium",
    "chromium": "Chromium",
    "firefox": "Firefox",
    "kitty": "Kitty"
};

function proper(app) {
    var key = String(app || "").trim().toLowerCase();
    if (prettyNames[key]) return prettyNames[key];
    var clean = String(app || "").replace(/\s*\(.*?\)\s*/g, "").trim();
    if (!clean) return "Window";
    var stem = clean.split(/[.\/]/).pop().replace(/[-_]+/g, " ").trim();
    if (prettyNames[stem.toLowerCase()]) return prettyNames[stem.toLowerCase()];
    return stem ? stem.charAt(0).toUpperCase() + stem.slice(1) : "Window";
}

function inFocus(app, title) {
    var name = proper(app);
    var showing = String(title || "").trim();
    var bareTitle = showing.toLowerCase().replace(/\s*\(.*?\)\s*/g, "").replace(/[^a-z0-9]+/g, "");
    var bareName = name.toLowerCase().replace(/[^a-z0-9]+/g, "");
    var bareApp = String(app || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
    if (bareTitle === bareName || bareTitle === bareApp || bareTitle === "")
        showing = "";
    else {
        // Strip leading "T3 Code — " or trailing " — Zen Browser" noise
        var reLead = new RegExp("^" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*[-—·|:]\\s*", "i");
        showing = showing.replace(reLead, "").trim();
    }
    return [name, showing];
}

function escape(text) {
    return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function spokenTime(date) {
    var minutes = Math.round((date.getHours() * 60 + date.getMinutes()) / 5) * 5;
    var hour = Math.floor(minutes / 60) % 24, past = minutes % 60;
    var steps = { 5: "five", 10: "ten", 15: "quarter", 20: "twenty", 25: "twenty-five", 30: "half" };
    function named(h) {
        h = h % 24;
        if (h === 0) return "midnight";
        if (h === 12) return "noon";
        return numbers[h % 12];
    }
    if (past === 0) {
        var whole = named(hour);
        return whole === "midnight" || whole === "noon" ? whole : whole + " o'clock";
    }
    if (past <= 30) return steps[past] + " past " + named(hour);
    return steps[60 - past] + " to " + named(hour + 1);
}

var weekdays = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
var months = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

function headline(now) {
    return "It is " + spokenTime(now) + " on a " + weekdays[now.getDay()] + ".";
}

function list(items) {
    if (items.length <= 1) return items.join("");
    return items.slice(0, -1).join(", ") + " and " + items[items.length - 1];
}

function rest(query, name) {
    var typed = String(query || "");
    if (!typed) return "";
    return String(name || "").toLowerCase().indexOf(typed.toLowerCase()) === 0 ? String(name).slice(typed.length) : "";
}

function sky(now, latitude) {
    var degrees = parseFloat(latitude);
    if (!isFinite(degrees)) degrees = 50;
    var lat = degrees * Math.PI / 180;
    var start = new Date(now.getFullYear(), 0, 0);
    var day = Math.floor((now - start) / 86400000);
    var tilt = -23.44 * Math.cos(2 * Math.PI * (day + 10) / 365) * Math.PI / 180;
    var half = Math.acos(Math.max(-1, Math.min(1, -Math.tan(lat) * Math.tan(tilt)))) / Math.PI * 12;
    var winter = Math.max(new Date(now.getFullYear(), 0, 1).getTimezoneOffset(), new Date(now.getFullYear(), 6, 1).getTimezoneOffset());
    var noon = 12 + (winter - now.getTimezoneOffset()) / 60;
    var rise = noon - half, set = noon + half;
    var hour = now.getHours() + now.getMinutes() / 60 + now.getSeconds() / 3600;
    var up = hour >= rise && hour <= set;
    var night = 24 - (set - rise);
    var progress = up ? (hour - rise) / Math.max(set - rise, 0.01) : ((hour - set + 24) % 24) / Math.max(night, 0.01);
    var edge = Math.min(Math.abs(hour - rise), Math.abs(hour - set), 24 - Math.abs(hour - rise), 24 - Math.abs(hour - set));
    var light = Math.max(0, Math.min(1, 0.5 + (up ? 1 : -1) * edge / 1.5));
    if (half >= 12) { up = true; light = 1; progress = hour / 24; }
    if (half <= 0) { up = false; light = 0; progress = hour / 24; }
    var monthsElapsed = (now.getTime() - Date.UTC(2000, 0, 6, 18, 14)) / 86400000 / 29.530588853;
    return { progress: Math.max(0, Math.min(1, progress)), light: light, phase: monthsElapsed - Math.floor(monthsElapsed), rise: rise, set: set };
}

function ago(ms) {
    var minutes = Math.max(0, Math.round(ms / 60000));
    if (minutes < 1) return "just now";
    if (minutes < 60) return minutes + " min";
    if (minutes < 60 * 36) return Math.round(minutes / 60) + " h";
    return Math.round(minutes / 1440) + " d";
}

function lasting(ms) {
    var minutes = Math.max(0, Math.round(ms / 60000));
    if (minutes < 60) return minutes + " min";
    return Math.floor(minutes / 60) + " h" + (minutes % 60 ? " " + (minutes % 60) + " min" : "");
}

function hourMinute(when) {
    var d = new Date(when);
    return ("0" + d.getHours()).slice(-2) + ":" + ("0" + d.getMinutes()).slice(-2);
}

function dayKey(when) {
    var d = new Date(when);
    return d.getFullYear() + "-" + ("0" + (d.getMonth() + 1)).slice(-2) + "-" + ("0" + d.getDate()).slice(-2);
}

function dayPart(when) {
    var d = new Date(when);
    return (d.getHours() * 3600 + d.getMinutes() * 60 + d.getSeconds()) / 86400;
}

function noteSpan(spans, now, desk, name) {
    var next = spans.slice();
    var last = next[next.length - 1];
    if (last && last.desk === desk && last.name === name && now - last.to < 150000)
        next[next.length - 1] = { from: last.from, to: now, desk: desk, name: name };
    else
        next.push({ from: now, to: now, desk: desk, name: name });
    return next;
}

function dayStats(spans) {
    var total = 0, tally = {}, longest = { ms: 0, from: 0 }, run = null;
    (spans || []).forEach(function(s) {
        var ms = Math.max(0, s.to - s.from);
        total += ms;
        var name = String(s.name || "").replace(/ \+\d+$/, "");
        tally[name] = (tally[name] || 0) + ms;
        if (run && s.from - run.to < 300000) run.to = s.to;
        else run = { from: s.from, to: s.to };
        if (run.to - run.from > longest.ms) longest = { ms: run.to - run.from, from: run.from };
    });
    var names = Object.keys(tally).map(function(name) { return { name: name, ms: tally[name] }; })
        .sort(function(a, b) { return b.ms - a.ms; });
    return { total: total, names: names, longest: longest };
}

function parseLyrics(text) {
    var lines = [];
    String(text || "").split(/\r?\n/).forEach(function(row) {
        var stamps = [], rest = row, found;
        while ((found = /^\s*\[(\d+):(\d+(?:[.:]\d+)?)\]/.exec(rest))) {
            stamps.push(Number(found[1]) * 60 + Number(found[2].replace(":", ".")));
            rest = rest.slice(found[0].length);
        }
        stamps.forEach(function(at) { lines.push({ at: at, text: rest.trim() }); });
    });
    return lines.sort(function(a, b) { return a.at - b.at; });
}

function lineAt(lines, position) {
    var at = -1;
    for (var i = 0; i < lines.length && lines[i].at <= position + 0.15; i++) at = i;
    return at;
}

function bestLyrics(answers, length) {
    var best = null;
    (Array.isArray(answers) ? answers : []).forEach(function(a) {
        if (!a || !a.syncedLyrics) return;
        var off = length > 0 ? (a.duration > 0 ? Math.abs(a.duration - length) : 10) : 0;
        if (!best || off < best.off) best = { off: off, text: a.syncedLyrics };
    });
    return best && best.off <= 12 ? parseLyrics(best.text) : [];
}
