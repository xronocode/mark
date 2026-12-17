#!/usr/bin/env python3
# FILE: tools/cli-e2e-guest.py
# START_MODULE_CONTRACT
#   PURPOSE: Guest-side UI helper of the mark cli end-to-end run: add a workspace folder through the
#            native Open panel and type keys into the editor, as real key transitions and menu actions.
#   SCOPE: Runs inside the tart guest only, against the already running Mark, through the guest's
#          accessibility automation tool. No product hook, no host input, no file writes.
#   DEPENDS: Python standard library and the cua-driver automation tool in the guest image.
#   LINKS: M-046; V-M-046; C-AGENT-CLI T-070.
#   ROLE: SCRIPT
#   MAP_MODE: LOCALS
# END_MODULE_CONTRACT
# START_MODULE_MAP
#   DRIVER - path of the automation tool in the guest image
#   call - one automation tool call
#   windows - top-level windows of the app
#   wait - poll a predicate
#   panel - the native Open panel window, if shown
#   tree - accessibility tree text of a window
#   press - one real key transition
#   add_folder - File, Add Folder, then the path typed into the Go to sheet and confirmed
#   keys - one real key transition per character
# END_MODULE_MAP
# START_CHANGE_SUMMARY
#   - 2026-12-16 C-AGENT-CLI T-070: initial helper.
# END_CHANGE_SUMMARY
"""Usage: cli-e2e-guest.py add-folder PID ABSOLUTE_PATH | keys PID TEXT"""
import json, re, subprocess, sys, time

DRIVER = '/Applications/CuaDriver.app/Contents/MacOS/cua-driver'


def call(tool, pid, **kw):
    kw['pid'] = pid
    kw['session'] = 'mark-cli-e2e'
    r = subprocess.run([DRIVER, 'call', tool, json.dumps(kw)], capture_output=True, text=True, timeout=90)
    try:
        return json.loads(r.stdout)
    except ValueError:
        return {}


def windows(pid):
    return call('list_windows', pid).get('windows', [])


def wait(predicate, seconds=10):
    end = time.time() + seconds
    while time.time() < end:
        value = predicate()
        if value:
            return value
        time.sleep(0.3)
    return None


def panel(pid):
    return next((w for w in windows(pid) if w['layer'] == 8 and w['title'] == 'Open'), None)


def tree(pid, window_id):
    return call('get_window_state', pid, window_id=window_id).get('tree_markdown', '')


def press(pid, window_id, key):
    return call('press_key', pid, window_id=window_id, key=key, delivery_mode='foreground')


def add_folder(pid, path):
    stale = panel(pid)
    if stale:
        press(pid, stale['window_id'], 'escape')
        wait(lambda: panel(pid) is None, 5)
    main = next(w for w in windows(pid) if w['layer'] == 0 and w['is_on_screen'])
    call('invoke_menu', pid, window_id=main['window_id'], path=['File', 'Add Folder...'], delivery_mode='foreground')
    found = wait(lambda: panel(pid), 15)
    if not found:
        sys.exit('open panel did not appear')
    wid = found['window_id']
    time.sleep(1.5)
    for _ in range(3):
        press(pid, wid, '/')
        time.sleep(1.0)
        if wait(lambda: 'GoToWindow' in tree(pid, wid), 4):
            break
    else:
        sys.exit('go-to sheet did not appear')
    # The sheet already holds "/"; type the rest as real key transitions. The fixture
    # path is letters, digits and slashes only, which is what the key vocabulary covers.
    for ch in path[1:]:
        if ch.isupper():
            result = call('press_key', pid, window_id=wid, key=ch.lower(), modifiers=['shift'], delivery_mode='foreground')
        else:
            result = press(pid, wid, ch)
        if result.get('code') or result.get('refusal'):
            sys.exit('key %r failed: %s' % (ch, result.get('code') or result.get('refusal')))
        time.sleep(0.12)
    time.sleep(0.5)
    press(pid, wid, 'return')
    if not wait(lambda: 'GoToWindow' not in tree(pid, wid), 8):
        sys.exit('the go-to sheet did not close')
    time.sleep(0.8)
    def open_button():
        state = call('get_window_state', pid, window_id=wid)
        match = re.search(r'\[(\d+)\] AXButton "Open" \[id=OKButton', state.get('tree_markdown', ''))
        return '%s:%s' % (state['snapshot_id'], match.group(1)) if match else None

    token = wait(open_button, 12)
    if not token:
        sys.exit('the Open button was not found')
    call('click', pid, window_id=wid, element_token=token, delivery_mode='foreground')
    if not wait(lambda: panel(pid) is None, 10):
        sys.exit('the open panel did not close')


def keys(pid, text):
    window_id = next(w for w in windows(pid) if w['layer'] == 0 and w['is_on_screen'])['window_id']
    for key in text:
        result = press(pid, window_id, key)
        if result.get('code') or result.get('refusal'):
            sys.exit('key %s failed: %s' % (key, result.get('code') or result.get('refusal')))
        time.sleep(0.15)


if __name__ == '__main__':
    action = sys.argv[1]
    if action == 'add-folder':
        add_folder(int(sys.argv[2]), sys.argv[3])
    elif action == 'keys':
        keys(int(sys.argv[2]), sys.argv[3])
    else:
        sys.exit('unknown action')
