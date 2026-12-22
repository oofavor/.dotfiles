"""Dasi presets and login restore. Only launch known applications, never saved argv."""
import json
import os
import re
import select
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(os.getenv('XDG_STATE_HOME') or Path.home() / '.local/state') / 'dasi-sessions'
SLOTS = {'code', 'web', 'chat', 'notes', 'misc'}
APPS = {
    'com.mitchellh.ghostty': 'ghostty', 'dev.shuv.rex-rune': 'rex-rune',
    'com.t3tools.T3Code': 't3code-desktop', 'zen-twilight': 'zen-twilight',
    'chromium': 'chromium', 'org.telegram.desktop': 'Telegram',
    'obsidian': 'obsidian', 'Throne': 'Throne',
}
DEFAULT = {'apps': {'com.mitchellh.ghostty': 'code', 'zen-twilight': 'web', 'Throne': 'misc'},
           'focus': 'com.mitchellh.ghostty', 'slot': 'code'}


def niri(*args):
    return sp.check_output(['niri', 'msg', '-j', *args], timeout=3)


def windows():
    # One representative per app; prefer the focused window when there are several.
    rows = json.loads(niri('windows'))
    return {w['app_id']: w for w in sorted(rows, key=lambda w: w['is_focused'])
            if w['app_id'] in APPS and w.get('parent_id') is None}


def snapshot():
    spaces = json.loads(niri('workspaces'))
    slots = {s['id']: s['name'] for s in spaces if s['name'] in SLOTS}
    wins = windows()
    return {
        'apps': {app: slots[w['workspace_id']] for app, w in wins.items() if w['workspace_id'] in slots},
        'focus': next((a for a, w in wins.items() if w['is_focused']), None),
        'slot': next((s['name'] for s in spaces if s['is_focused'] and s['name'] in SLOTS), None),
    }


def save(path, data):
    if not data['apps']:
        return False
    ROOT.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode='w', dir=ROOT, delete=False) as f:
        tmp = Path(f.name)
    try:
        tmp.write_text(json.dumps(data))
        os.replace(tmp, path)
    except Exception:
        tmp.unlink(missing_ok=True)
        raise
    return True


def load(path):
    try:
        data = json.loads(path.read_text())
        apps = {a: s for a, s in data['apps'].items() if a in APPS and s in SLOTS}
        if apps:
            return {'apps': apps, 'focus': data.get('focus'), 'slot': data.get('slot')}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        pass
    return None


def restore(data):
    pending = data['apps'].copy()
    slots = {s['id']: s['name'] for s in json.loads(niri('workspaces'))}
    current = windows()
    for app in pending.keys() - current.keys():
        try:
            sp.Popen([APPS[app]], start_new_session=True)
        except FileNotFoundError:
            continue
    deadline = time.monotonic() + 12
    while pending:
        for app in pending.keys() & current.keys():
            win = current[app]
            slot = pending.pop(app)
            if slot != slots.get(win['workspace_id']):
                niri('action', 'move-window-to-workspace', '--window-id', str(win['id']), '--focus', 'false', slot)
        if not pending or time.monotonic() >= deadline:
            break
        time.sleep(0.25)
        slots = {s['id']: s['name'] for s in json.loads(niri('workspaces'))}
        current = windows()
    focus = current.get(data['focus'])
    if focus and data['focus'] in data['apps']:
        niri('action', 'focus-window', '--id', str(focus['id']))
    elif data['slot'] in SLOTS:
        niri('action', 'focus-workspace', data['slot'])
    return len(pending)


def watch(path):
    # Debounce compositor events, preserving the last nonempty layout during logout.
    previous = load(path)
    with sp.Popen(['niri', 'msg', '-j', 'event-stream'], stdout=sp.PIPE, bufsize=0) as stream:
        buf = b''
        due = None
        while True:
            if due and time.monotonic() >= due:
                current = snapshot()
                if current != previous and save(path, current):
                    previous = current
                due = None
            timeout = None if due is None else max(0, due - time.monotonic())
            if not select.select([stream.stdout], [], [], timeout)[0]:
                continue
            chunk = stream.stdout.read(65536)
            if not chunk:
                return
            *lines, buf = (buf + chunk).split(b'\n')
            for line in lines:
                event = next(iter(json.loads(line)))
                if event in ('WindowsChanged', 'WindowOpenedOrChanged', 'WindowClosed',
                             'WindowFocusChanged', 'WorkspaceActivated', 'WorkspacesChanged'):
                    due = due or time.monotonic() + 4


def run(args):
    if args == ['login']:
        path = ROOT / 'last.json'
        restore(load(path) or DEFAULT)
        watch(path)
        return
    if len(args) != 2 or args[0] not in ('save', 'restore') or not re.fullmatch(r'[A-Za-z0-9_-]{1,40}', args[1]):
        raise SystemExit('dasi-session save|restore NAME')
    op, name = args
    path = ROOT / f'preset-{name}.json'
    if op == 'save':
        return f'Saved {name}' if save(path, snapshot()) else 'Open a supported app on a named workspace first.'
    data = load(path)
    if not data:
        return f'No preset named {name}. Try session save {name}.'
    missing = restore(data)
    return f'{missing} apps did not open. Check the preset.' if missing else f'Restored {name}'


if __name__ == '__main__':
    args = sys.argv[1:]
    try:
        message = run(args)
    except (OSError, sp.SubprocessError):
        message = None if args == ['login'] else 'Could not access Niri or session storage. Try again after login.'
    if message:
        sp.run(['notify-send', '-a', 'Dasi', 'Workspaces', message], check=False)
