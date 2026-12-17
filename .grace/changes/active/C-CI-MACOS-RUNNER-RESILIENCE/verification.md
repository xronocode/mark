# CI macOS runner resilience verification

The change adds an automatic bounded rerun for jobs cancelled before a runner was assigned, labels such cancellations in the aggregate status, and documents the manual rerun procedure. The required checks are unchanged and a cancelled job never counts as success.

Measured baseline (latest 100 runs): 39 cancelled jobs, 38 with no runner and no executed step, 36 on macOS, waits of 11 to 102 minutes; 10 of 22 test runs affected; 18 aggregate status jobs red without a failing test.

The must-pass command runs the classifier and workflow structure tests together with the existing workflow policy tests. Hosted behavior is observed on the pull request: ordinary runs stay green or red exactly as before, and a macOS shortage now ends in an automatic rerun of only the cancelled jobs.
