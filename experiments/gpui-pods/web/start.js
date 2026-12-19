import init from "./gpui-pods.js";
init().catch((error) => {
  document.body.textContent =
    "The Pods preview could not start. Check WebAssembly and WebGPU or WebGL2 support, then reload.";
  console.error(error);
});
