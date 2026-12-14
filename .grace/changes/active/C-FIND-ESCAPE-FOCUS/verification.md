# Find Escape focus verification

- The closed-state test failed before the repair because Find emitted a selection-changing search on Escape. Trusted Escape release also moved the active tab's focus into the editor in Chromium and WebKit.
- After the repair, the focused component run passed 60 tests. The production renderer build passed. The complete tab-strip browser suite passed 18 tests across Chromium and WebKit.
- Installed Windows verification is pending. AC-03 requires opening and dismissing the native saved-tab context menu, checking retained focus and continuing the full keyboard route on the corrected package.
