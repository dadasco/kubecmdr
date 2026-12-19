// The React adapter evaluates inventory requests in a separate WASM module.
// GPUI links the Rust model directly and only imports the shared transport.
import { loadModel } from "./wasm";
import * as transport from "./webTransport";
export type { WebSession } from "./webTransport";
export { receiveVolume } from "./volumeWeb";

export async function webHost(session?: transport.WebSession) {
  return { ...(await transport.webHost(session)), evaluate: await loadModel() };
}

export async function createHost() {
  return { ...(await transport.createHost()), evaluate: await loadModel() };
}
