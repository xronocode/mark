# Quick open debounce fixture verification

The change makes the unload test in the quick open suite await the cancellation behavior of its debounce double. The double mirrors the rejection of the production cancel function, so the test observes that rejection explicitly instead of continuing before it happens.

The acceptance criterion requires the test to observe the rejection, confirm that no walk started, and leave no scheduled timer after the test completes. The must-pass command runs `tests/renderer/commands/quickOpen-deep.test.js` and `tests/renderer/commands/quickOpen.test.js` under vitest. The durable scope is M-011 with verification anchor V-M-011.

The candidate's full regression passed these commands on the frozen 2.9.2 candidate; the release-train acceptance journal records the per-condition evidence.
