# Compact Quick settings keyboard verification

The exact renderer reproduced the original compact test failure in twelve consecutive Chromium runs. Event traces place the first Tab after the blurred Quick settings control on Theme. The route then reaches the editor, where Tab is intentionally handled as an editing key.

On the same built renderer, the corrected fixture passed twelve consecutive Chromium runs. Escape closes the open panel. Shift+Tab reaches Standard and Tab reaches Quick settings. The existing screenshot, computed outline and state assertions run before Tab leaves the control. Shift+Tab returns to Quick settings and Space opens the panel.

GRACE target and final checks rebuilt the renderer and passed the tracked Chromium test. The full hosted renderer workflow is the remaining acceptance gate for this test repair.
