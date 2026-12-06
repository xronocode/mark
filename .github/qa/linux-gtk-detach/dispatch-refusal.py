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
operand = re.match(r"(?:tbz|tbnz)\s+([wx]\d+)", site["asm"])[1]
register = "x" + operand[1:]
save("gtk-transport-location.json", {
    "channelSymbol": channel_symbol, "gateSymbol": close_symbol,
    "site": site, "operand": operand, "register": register, "instructionsBeforeDecision": [item for item in instructions if item["addr"] <= site["addr"]],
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
    before = int(gdb.selected_frame().read_register(register))
    if before & 1:
        raise gdb.GdbError("The event channel already reports a disconnected receiver")
    gdb.execute(f"set ${register} = {before | 1}")
    passed = int(gdb.selected_frame().read_register(register))
    if passed != before | 1:
        raise gdb.GdbError("Scoped register fault did not take effect")
    channel.enabled = False
    armed.unlink()
    save("gtk-transport-fault.json", {
        "pid": gdb.selected_inferior().pid, "site": site, "stack": stack,
        "register": register, "registerBefore": before, "registerPassed": passed,
    })
