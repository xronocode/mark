# Local image access verification

- Four new tests in the filesystem module cover AC-01 to AC-03: an image in a subfolder of a single-file document is read with the document's folder as its fence; other file kinds, mismatched bytes, paths above the folder, an outward symbolic link, a relative path and another editor are refused; signatures are checked per kind.
- The filesystem test module passed 49 tests. The full Rust suite passed 888 tests with 3 ignored.
- Installed direct-build check (AC-04) is pending.
