// The React adapter evaluates inventory requests in a separate WASM module.
// GPUI links the Rust model directly and only imports the shared transport.
import { loadModel } from "./wasm";
import * as transport from "./webTransport";
export type { WebSession } from "./webTransport";
export { receiveVolume } from "./volumeWeb";

async function withModel(
  host: Awaited<ReturnType<typeof transport.createHost>>,
) {
  const { closeTab, ...client } = host;
  try {
    return { ...client, evaluate: await loadModel() };
  } catch (error) {
    closeTab?.();
    throw error;
  }
}

export async function webHost(session?: transport.WebSession) {
  return withModel(await transport.webHost(session));
}

export async function createHost() {
  return withModel(await transport.createHost());
}
