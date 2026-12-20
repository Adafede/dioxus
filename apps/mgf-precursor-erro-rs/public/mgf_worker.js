// SPDX-License-Identifier: AGPL-3.0-only
// SPDX-FileCopyrightText: Contributors to the mgf-precursor-erro-rs project
//
// Recalibration worker. Imports the app module named by `?module=`, then
// answers `{id, request}` messages with `{id, response}` or `{id, error}`.
// Its first message is `{ready: true}` or `{fatal}`.

const moduleUrl = new URL(self.location.href).searchParams.get("module");

const ready = (async () => {
  const app = await import(moduleUrl);
  await app.default();
  return app;
})();

ready.then(
  () => self.postMessage({ ready: true }),
  (err) => self.postMessage({ fatal: String(err) }),
);

self.onmessage = async (event) => {
  const { id, request } = event.data;
  try {
    const app = await ready;
    const response = app.mgf_worker_fit(request);
    self.postMessage({ id, response }, [response.buffer]);
  } catch (err) {
    self.postMessage({ id, error: String(err) });
  }
};
