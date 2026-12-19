import init from "./pod-lab.js";
init().catch((error) => {
  document.body.textContent = String(error);
  console.error(error);
});
