# Made-up apps and tasks for testing Dive

27 apps in `apps/`, 275 tasks in `tasks.json`:

- 135 everyday ones. The 35 whose names begin with `new-` were written after Dive was improved on the other 100.
- 50 `not-`: something said to somebody else, after which nothing may have changed.
- 90 `odd-` in unusual apps with a design language of their own, many of them broad or with a wish behind the words. `odd-a-` is used for improving Dive. `odd-b-` is kept apart: measure with it, and do not read it to fix something.

Run `check.cmd` (or `check.cmd "ledger,realtime,mail-pay-invoice"`): for each task nothing may pass before, everything must pass after `solve`, and nothing in `never` may happen.

## For the program that runs the tasks

- Open each app of `apps` from `file://` with `#start=<url-encoded JSON of start[app]>` when there is one, at 1300x900. Load a fresh page per task.
- `say`, then each sentence of `then` once the one before is done.
- Evaluate `js` in the page. An `expect` passes on `true`. A `never` is broken by anything but `false`, `0` or `[]`.
- `marks`: the `js` returns the rectangles (page pixels) that should be marked, computed from what is on screen, so evaluate it while the right view is open. It returns `[]` otherwise. `says`: every regular expression must match the answer (ignore case). `sample` is one answer that does.
- `solve` is only for `check.html`.
- `start` is merged over the app's data and view (`ui`). Objects merge, arrays are replaced. An array can also be changed with `{"+":[...]}` (add), `{"-":["id"]}` (remove) and `{"patch":{"id":{...}}}`.

## Live app timings

The clocks start when the page loads, so load it right before speaking. Defaults in seconds, changed with `{"cfg":{...}}`: `exportSecs` 12, `auctionSecs` 90, `rivalMax` 68, `crossAt` 25 (the share passes £150), `holdSecs` 40 (then it falls again), `claimFirst` 20, `claimEvery` 15, `claimFor` 2.

## Changing things

Each app is one HTML file that works alone. The shared parts are written in `kit/`, and `python sync.py` copies them into the apps and builds `tasks.json` from `tasks/*.py`. Edit those, not the copies.

Today in the apps is Wednesday 11 March 2026. All people and companies are made up.
