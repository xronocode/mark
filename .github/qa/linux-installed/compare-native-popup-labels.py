import json
from pathlib import Path
import sys

directory = Path(sys.argv[1])
phases = ("before-peer", "after-peer-close")
parent_labels = ["File", "Edit", "View", "Window", "Help"]
view_labels = ["Toggle Sidebar", "Toggle Tab Bar", "Open documents", "Outline", "Status Bar"]

def inventory(phase, part):
    path = directory / f"toolbar-ab-{phase}-{part}-accessibility.json"
    data = json.loads(path.read_text())
    assert data["status"] == "captured"
    visible = [node for node in data["menuNodes"] if node["showing"] and node["bounds"]]
    if part == "root":
        popup = [node for node in visible if node["role"] == "menu" and not node["name"] and node["bounds"][3] > 100]
        groups = [
            [child for child in visible if child["role"] == "menu" and child["path"][:-1] == node["path"]]
            for node in popup
        ]
        rows, = [group for group in groups if len(group) == len(parent_labels)]
        expected = parent_labels
    else:
        first = [node for node in visible if node["role"] == "check menu item"]
        assert first
        group = first[0]["path"][:-1]
        rows = [node for node in visible if node["path"][:-1] == group]
        expected = view_labels
    rows = sorted(rows, key=lambda node: node["bounds"][1])[:len(expected)]
    assert len(rows) == len(expected)
    return {
        "pid": data["pid"],
        "expected": expected,
        "names": [row["name"] for row in rows],
        "bounds": [row["bounds"] for row in rows],
    }

observations = {phase: {part: inventory(phase, part) for part in ("root", "view")} for phase in phases}
assert len({item["pid"] for phase in observations.values() for item in phase.values()}) == 1
differences = []
for part in ("root", "view"):
    left, right = (observations[phase][part] for phase in phases)
    differences.extend({"menu": part, "label": expected, "before": before, "after": after}
                       for expected, before, after in zip(left["expected"], left["names"], right["names"])
                       if before != after)
(directory / "toolbar-label-peer-close-comparison.json").write_text(
    json.dumps({"observations": observations, "differences": differences}, indent=2) + "\n"
)
for phase, menus in observations.items():
    for menu, snapshot in menus.items():
        assert snapshot["names"] == snapshot["expected"], (phase, menu, snapshot["names"], differences)
