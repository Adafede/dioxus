// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the lipid-selecto-rs project
//
// Classification worker. Imports the app module named by `?module=`, loads
// the LMSD index next to this script, then answers `{id, request}` messages
// with `{id, response}` or `{id, error}`. Its first message is
// `{ready: true, indexError}` or `{fatal}`.

const moduleUrl = new URL(self.location.href).searchParams.get("module");

const ready = (async () => {
  const app = await import(moduleUrl);
  await app.default();
  let indexError = null;
  try {
    const resp = await fetch("lmsd_index.bin");
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    app.lipid_worker_load_index(new Uint8Array(await resp.arrayBuffer()));
  } catch (err) {
    indexError = String(err && err.message ? err.message : err);
  }
  return { app, indexError };
})();

ready.then(
  ({ indexError }) => self.postMessage({ ready: true, indexError }),
  (err) => self.postMessage({ fatal: String(err) }),
);

self.onmessage = async (event) => {
  const { id, request } = event.data;
  try {
    const { app } = await ready;
    const response = app.lipid_worker_classify(request);
    self.postMessage({ id, response }, [response.buffer]);
  } catch (err) {
    self.postMessage({ id, error: String(err) });
  }
};
