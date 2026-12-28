// Never print the input or JSON parser errors, which may contain the input.
export function validDesktopClient(json) {
  try {
    const installed = JSON.parse(json)?.installed;
    return [installed?.client_id, installed?.client_secret].every(
      (value) => typeof value === "string" && value.trim().length > 0,
    );
  } catch {
    return false;
  }
}
if (
  import.meta.main &&
  !validDesktopClient(process.env.KUBECMDR_DESKTOP_OAUTH_JSON)
) {
  console.error(
    "Set KUBECMDR_DESKTOP_OAUTH_JSON to a Google Desktop OAuth client JSON before packaging the desktop release.",
  );
  process.exitCode = 1;
}
