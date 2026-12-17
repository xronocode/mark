# Local image failed state verification

- Before the repair, the refused-read test failed: the image block stayed in the loading state. After the repair, both tests in `tests/renderer/muya/load-image-async.test.js` pass.
- Installed-build check (AC-03) is pending.
