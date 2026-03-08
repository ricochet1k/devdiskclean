# Testing Agent Guidance

## Filesystem Mocking
Since this tool deletes files, testing must be rigorous.
* **Do Not Test on Real User Data:** Use `tempfile` crate to create isolated directory structures for every test.
* **Unit Tests:** Test individual `Cleaner` implementations against specific folder structures (e.g., a dummy `node_modules` with a `package.json`).
* **Integration Tests:** Verify that the "Dry Run" mode accurately reports sizes without actually calling `std::fs::remove_dir_all`.

## Test Scenarios
1. **Empty Project:** Ensure no false positives.
2. **Deeply Nested Project:** Ensure the walker finds `node_modules` even 3 levels deep.
3. **Locked Files:** Ensure the tool handles permission errors gracefully.
