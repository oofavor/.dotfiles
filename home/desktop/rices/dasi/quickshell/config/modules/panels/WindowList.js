.pragma library

// Keep titles out of the model, including its search terms, during screen sharing.
function collect(windows, desks, slots, history, focused, privateMode, appName) {
    const result = [];
    for (const w of Object.values(windows)) {
        const ws = desks.find(d => d.id === w.workspace_id);
        const desk = slots[ws?.name]?.label || ws?.name || (ws ? 'Desk ' + ws.idx : 'Other');
        const app = appName(w.app_id);
        const title = privateMode ? '' : (w.title || '').replace(/\s+/g, ' ').trim();
        const pos = w.layout?.pos_in_scrolling_layout;
        const location = pos ? `Col ${pos[0]} · Row ${pos[1]}` : w.is_floating ? 'Float' : '';
        result.push({
            id: w.id, app, desk, location, order: slots[ws?.name]?.order ?? (10 + (ws?.idx ?? 0)),
            current: w.id === focused,
            title: title && title !== app ? title : app,
            terms: [desk, app, title, w.app_id, ws?.output].join(' ').toLowerCase()
        });
    }
    // The current window comes last so Enter always returns to the previous one.
    return result.sort((a, b) => Number(a.current) - Number(b.current)
        || (history[b.id] || 0) - (history[a.id] || 0) || a.id - b.id);
}

function filter(rows, query, desk) {
    const terms = query.toLowerCase().trim().split(/\s+/);
    return rows.filter(r => (!desk || r.desk === desk) && terms.every(t => r.terms.includes(t)));
}

// Keep the desk strip in bar order, independent of recent focus changes.
function desks(rows) {
    const ordered = rows.slice().sort((a, b) => a.order - b.order);
    return ['', ...new Set(ordered.map(r => r.desk))];
}
