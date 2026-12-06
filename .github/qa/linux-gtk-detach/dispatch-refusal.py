"""Run the installed ARM64 package and refuse one GTK menu dispatcher send."""
import json
import os
from pathlib import Path
import re

import gdb

evidence = Path(os.environ["QA_GTK_EVIDENCE"])
armed = evidence / "arm-gtk-detach"
gdb.execute("set pagination off")
gdb.execute("set confirm off")
gdb.execute("set disable-randomization off")
gdb.execute("set startup-with-shell off")
gdb.execute("starti")


def save(name, data):
    file = evidence / name
    pending = file.with_suffix(".pending")
    pending.write_text(json.dumps(data, indent=2) + "\n")
    pending.replace(file)


def address(symbol):
    return int(gdb.parse_and_eval(f"(void *) &'{symbol}'"))


symbols = (evidence / "installed-symbols.txt").read_text().splitlines()
close_symbol, = [symbol for symbol in symbols if symbol.endswith("21destroy_editor_window")]
channel_symbols = [
    symbol for symbol in symbols
    if re.search(r"crossbeam_channel.*4list.*tauri_runtime_wry7Message.*10start_send", symbol)
]
assert len(channel_symbols) == 1, channel_symbols
channel_symbol = channel_symbols[0]
start = address(channel_symbol)
architecture = gdb.selected_frame().architecture()
instructions = architecture.disassemble(start, count=128)
site = next(item for item in instructions
            if re.match(r"(tbz|tbnz)\s+[wx]\d+,\s*#(?:0x)?0\s*,", item["asm"]))
branch = re.match(r"tbnz\s+w\d+,\s*#(?:0x)?0\s*,\s*(0x[0-9a-f]+)", site["asm"])
assert branch, site
disconnected_target = int(branch[1], 16)
assert start < disconnected_target < start + 1024
save("gtk-transport-location.json", {
    "channelSymbol": channel_symbol, "gateSymbol": close_symbol, "site": site,
    "disconnectedTarget": disconnected_target,
    "instructionsBeforeDecision": [item for item in instructions if item["addr"] <= site["addr"]],
    "disconnectedArmInstructions": architecture.disassemble(disconnected_target, count=6),
})

channel = gdb.Breakpoint(f"*{site['addr']:#x}", internal=True)
channel.enabled = False
gate_address = address(close_symbol)
gate = gdb.Breakpoint(f"*{gate_address:#x}", internal=True)
(evidence / "pid.txt").write_text(f"{gdb.selected_inferior().pid}\n")
while gdb.selected_inferior().pid:
    gdb.execute("continue")
    if not gdb.selected_inferior().pid:
        break
    frame = gdb.selected_frame()
    pc = frame.pc()
    if pc == gate_address:
        if armed.is_file():
            channel.thread = gdb.selected_thread().global_num
            channel.enabled = True
        continue
    if pc != site["addr"] or not armed.is_file():
        raise gdb.GdbError(f"Unexpected debugger stop at {pc:#x}")
    stack = gdb.execute("bt 28", to_string=True)
    required = ("destroy_editor_window", "remove_menu", "run_on_main_thread", "send_user_message")
    if not all(name in stack for name in required):
        continue
    channel.enabled = False
    # The exact build's tbnz tests MARK_BIT in the local tail snapshot.
    # Follow its existing disconnected edge without modifying the channel.
    arrival = gdb.Breakpoint(f"*{disconnected_target:#x}", internal=True, temporary=True)
    arrival.thread = gdb.selected_thread().global_num
    gdb.execute(f"jump *{disconnected_target:#x}")
    if gdb.selected_frame().pc() != disconnected_target:
        raise gdb.GdbError("Scoped disconnection branch did not reach its compiled target")
    armed.unlink()
    save("gtk-transport-fault.json", {
        "pid": gdb.selected_inferior().pid, "site": site, "stack": stack,
        "disconnectedTarget": disconnected_target, "arrivalPc": gdb.selected_frame().pc(),
    })
