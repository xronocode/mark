import json
from collections import deque
from pathlib import Path
import sys

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

pid = int(sys.argv[1])
target = Path(sys.argv[2])
roles = {"menu", "popup menu", "menu bar", "menu item", "check menu item", "radio menu item", "separator"}
skip = {"document web", "document frame", "document text", "text", "table", "tree", "list"}
Atspi.init()
Atspi.set_timeout(350, 850)
desktop = Atspi.get_desktop(0)
applications = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
app = next((node for node in applications if node and node.get_process_id() == pid), None)
if app is None:
    target.write_text(json.dumps({"pid": pid, "status": "not_registered", "menuNodes": []}) + "\n")
    raise SystemExit(0)

nodes = []
queue = deque([(app, [])])
visited = 0
while queue and visited < 350:
    node, lineage = queue.popleft()
    if not node or len(lineage) >= 11:
        continue
    visited += 1
    role = node.get_role_name()
    if role in skip:
        continue
    if role in roles:
        state = node.get_state_set()
        rect = node.get_extents(Atspi.CoordType.SCREEN)
        nodes.append({
            "path": lineage,
            "role": role,
            "name": node.get_name() or "",
            "visible": state.contains(Atspi.StateType.VISIBLE),
            "showing": state.contains(Atspi.StateType.SHOWING),
            "checked": state.contains(Atspi.StateType.CHECKED),
            "bounds": [rect.x, rect.y, rect.width, rect.height] if rect else None,
        })
    count = min(node.get_child_count(), 90)
    if role == "menu" and not node.get_state_set().contains(Atspi.StateType.SHOWING):
        continue
    queue.extend((node.get_child_at_index(index), lineage + [index]) for index in range(count))

target.write_text(json.dumps({"pid": pid, "status": "captured", "menuNodes": nodes}, indent=2) + "\n")
