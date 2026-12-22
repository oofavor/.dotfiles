// Run with node --test home/desktop/rices/dasi/quickshell/test-panels.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

// Evaluate the actual Qt JS libraries, not JS reimplementations of them.
function library(file) {
    const source = readFileSync(new URL(`config/${file}.js`, import.meta.url), 'utf8');
    const context = { Date };
    runInNewContext(source.replace(/^\.pragma library/, ''), context);
    return context;
}
const shortcuts = library('modules/panels/Shortcuts');
const keys = JSON.parse(readFileSync(new URL('../../../niri/keys.json', import.meta.url), 'utf8'));
const rows = shortcuts.entries(keys, ['code', 'web', 'chat', 'notes', 'misc']);
const find = (query, group) => shortcuts.find(rows, query, group);

test('shortcut labels follow Niri keys and workspace count', () => {
    const changed = shortcuts.entries({ ...keys, connectors: 'Mod+Ctrl+a' }, ['one', 'two']);
    assert.equal(shortcuts.find(changed, 'Connectors', 1)[0][2], 'Super Ctrl A');
    assert.equal(shortcuts.find(changed, 'Switch workspace', 2)[0][2], 'Super 1–2');
    assert.equal(find('Connectors', 1)[0][2], 'Super A');
});
const { monthWeeks, shiftMonth } = library('common/RailLogic');

test('multiword search, aliases and category filtering', () => {
    assert.equal(find('  tmux   CTRL ', 0)[0][3], '@tmux ');
    assert.equal(find('worktree', 1).length, 1);
    assert.equal(find('ocr', 0)[0][2], 'Super Shift T');
    assert.equal(find('calendar', 4)[0][3], 'calendar');
    assert.equal(find('calendar', 3).length, 0);
    assert.equal(find('no-such-entry', 0).length, 0);
});

test('only approved destinations can be dispatched from shortcut lookup', () => {
    const allowed = new Set(['', '@tmux ', '@rex ', ';', '@ssh ', '@', 'dashboard', ':', 'index', 'calendar', '@notifications ', '@theme ']);
    for (const [, label, , route] of find('', 0)) {
        if (route != null) assert.ok(allowed.has(route), label);
    }
    for (const word of ['shutdown', 'lock screen', 'close window', 'shell command']) {
        const results = find(word, 0);
        assert.ok(results.length && results.every(row => row[3] == null), word);
    }
});

test('month navigation clamps the day at month end and rolls over years', () => {
    const cases = [
        [2024, 0, 31, 1, 2024, 1, 29], [2025, 2, 31, -1, 2025, 1, 28],
        [2026, 11, 19, 1, 2027, 0, 19], [2026, 0, 1, -1, 2025, 11, 1],
    ];
    for (const [year, month, day, offset, y, m, d] of cases) {
        const moved = shiftMonth(new Date(year, month, day), offset);
        assert.deepEqual([moved.getFullYear(), moved.getMonth(), moved.getDate(), moved.getHours()], [y, m, d, 12]);
    }
});

test('Monday-first weeks have all days, including six-row and ISO year boundaries', () => {
    assert.equal(monthWeeks(2027, 0, 1, new Date())[0].week, 53);
    for (let year = 2024; year < 2030; year++) {
        for (let month = 0; month < 12; month++) {
            const weeks = monthWeeks(year, month, 1, new Date(year, month, 15));
            const days = weeks.flatMap(w => w.days).filter(d => d.inMonth);
            assert.equal(days.length, new Date(year, month + 1, 0).getDate());
            assert.ok(days.every((d, i) => d.day === i + 1 && d.today === (i === 14)));
        }
    }
});

const windows = library('modules/panels/WindowList');
const openWindows = {
    8: {id: 8, workspace_id: 1, title: 'Private invoice', app_id: 'Zen', layout: {pos_in_scrolling_layout: [2, 1]}},
    7: {id: 7, workspace_id: 1, title: 'Docs', app_id: 'Zen'},
    3: {id: 3, workspace_id: 2, title: 'Build', app_id: 'Terminal', is_floating: true}
};
function collect(share = false, data = openWindows) {
    return windows.collect(data, [{id: 1, name: 'web'}, {id: 2, name: 'code'}],
        {web: {label: 'Web', order: 2}, code: {label: 'Code', order: 1}}, {3: 1, 8: 2, 7: 3}, 7, share, id => id);
}
test('index ranks by previous focus and preserves duplicate apps and tiling locations', () => {
    const rows = collect();
    assert.deepEqual(Array.from(rows, r => r.id), [8, 3, 7]);
    assert.equal(rows[0].location, 'Col 2 · Row 1');
    assert.deepEqual(Array.from(windows.desks(rows)), ['', 'Code', 'Web']);
    assert.equal(rows[1].location, 'Float');
    assert.equal(windows.filter(rows, 'INVOICE zen', 'Web')[0].id, 8);
    assert.equal(windows.filter(rows, 'zen', 'Code').length, 0);
    assert.equal(windows.filter(rows, '', 'Web').length, 2);
    assert.equal(find('window index', 0)[0][3], 'index');
});
test('sharing omits titles from search and display; closing a window drops its id', () => {
    const rows = collect(true);
    assert.doesNotMatch(JSON.stringify(rows), /invoice|docs|build/i);
    assert.equal(windows.filter(rows, 'invoice', '').length, 0);
    assert.equal(windows.filter(rows, 'zen', '').length, 2);
    assert.equal(collect(false, {3: openWindows[3], 7: openWindows[7]})[0].id, 3);
    assert.equal(collect(false, {}).length, 0);
});
