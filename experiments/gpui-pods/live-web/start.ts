import { formatTimestamp } from "../../../src/timestamp";
import { openWebVolume, receiveVolume } from "../../../src/volumeWeb";
import type { VolumeLauncher } from "../../../src/host";
import { createHost } from "../../../src/webTransport";
import type {
  Forward,
  Command,
  Frame,
  Resource,
  Subscription,
} from "../../../src/host";

declare const __GPUI_VOLUME_BROWSER__: boolean;
declare const __GPUI_WORKLOAD_ACTIONS__: boolean;
declare const __GPUI_POD_FILES__: boolean;
declare const __GPUI_PORT_FORWARDS__: boolean;
declare const __GPUI_POD_SHELLS__: boolean;
declare const __GPUI_YAML_EDITS__: boolean;
// Render expiry in a fresh document with no transport, renderer or credentials.
function sessionEnded(hosted: boolean) {
  const main = document.createElement("main");
  main.textContent = "Session ended. ";
  if (hosted) {
    const link = document.createElement("a");
    link.href = "/assets/gpui.html";
    link.textContent = "Reopen kubecmdr";
    main.append(link);
  } else {
    main.append("Press Enter in the server terminal and open a fresh link.");
  }
  document.body.replaceChildren(main);
}

// Keep the virtual cursor on unchanged rows during watches and age ticks.
// The canvas owns input and focus. This table adds no extra tab stops.
function resourceTable() {
  let previous = "";
  let visible = new Map<string, HTMLTableRowElement>();
  return (data: string) => {
    if (previous === data) return;
    previous = data;
    const container = document.getElementById("resource-table");
    if (!container) return;
    if (!data) {
      visible.clear();
      container.replaceChildren();
      return;
    }
    const [name, count, columns, rows]: [
      string,
      number,
      [string, string][],
      [[string, string | null, string], number, boolean, string[]][],
    ] = JSON.parse(data);
    let table = container.querySelector("table");
    if (!table || table.getAttribute("aria-label") !== name) {
      visible.clear();
      table = document.createElement("table");
      table.setAttribute("aria-label", name);
      table.createTHead().insertRow().setAttribute("aria-rowindex", "1");
      table.createTBody();
      container.replaceChildren(table);
    }
    table.setAttribute("aria-rowcount", String(count));
    const head = table.tHead!.rows[0];
    while (head.cells.length > columns.length) head.deleteCell(-1);
    columns.forEach(([title, sort], index) => {
      const cell =
        head.cells[index] ?? head.appendChild(document.createElement("th"));
      cell.scope = "col";
      cell.setAttribute("aria-sort", sort);
      if (cell.textContent !== title) cell.textContent = title;
    });
    const body = table.tBodies[0];
    const next = new Map<string, HTMLTableRowElement>();
    for (const [identity] of rows) {
      const key = JSON.stringify(identity);
      next.set(key, visible.get(key) ?? document.createElement("tr"));
    }
    for (const [key, row] of visible) if (!next.has(key)) row.remove();
    visible = next;
    rows.forEach(([identity, position, current, values], index) => {
      const row = visible.get(JSON.stringify(identity))!;
      if (body.rows[index] !== row)
        body.insertBefore(row, body.rows[index] ?? null);
      row.setAttribute("aria-rowindex", String(position));
      row.setAttribute("aria-current", String(current));
      while (row.cells.length > values.length) row.deleteCell(-1);
      values.forEach((value, i) => {
        const cell = row.cells[i] ?? row.insertCell();
        if (cell.textContent !== value) cell.textContent = value;
      });
    });
  };
}

async function start() {
  if (
    location.search === "?ended=hosted" ||
    location.search === "?ended=localWeb"
  ) {
    if (location.hash)
      history.replaceState(null, "", location.pathname + location.search);
    return sessionEnded(location.search === "?ended=hosted");
  }
  const child =
    __GPUI_VOLUME_BROWSER__ && location.search === "?volume"
      ? await receiveVolume()
      : undefined;
  const transport = child ? undefined : await createHost("gpui");
  const host = child?.host ?? transport!;
  // A signed-out hosted page can render Connections and start the fixed
  // Google redirect. It owns neither a tab credential nor an engine.
  const mode = child ? "volume" : (host.session?.mode ?? "signedOut");
  const signal = child
    ? host.volumeClosed!
    : (host.session?.signal ?? new AbortController().signal);
  let volumeOwner = new AbortController();
  const windows = new Map<number, VolumeLauncher>();
  if (__GPUI_VOLUME_BROWSER__)
    Object.assign(globalThis, {
      gpuiVolumeBootstrap() {
        if (!child || !child.ticket) return "";
        const data = JSON.stringify({
          ticket: child.ticket,
          info: host.volumeInfo,
        });
        child.ticket = "";
        return data;
      },
      async gpuiReserveVolume() {
        if (child || !connection || signal.aborted)
          throw new Error("Unavailable");
        const launcher = await openWebVolume(
          host,
          AbortSignal.any([signal, volumeOwner.signal]),
          true,
        );
        if (launcher.closed.aborted) throw new Error("Closed");
        windows.set(++nextId, launcher);
        return nextId;
      },
      async gpuiDeliverVolume(id: number, ticket: string, info: string) {
        const launcher = windows.get(id);
        if (!launcher) throw new Error("Closed");
        await launcher.deliver(ticket, JSON.parse(info));
      },
      gpuiControlVolume(id: number, focus: boolean) {
        const launcher = windows.get(id);
        if (!launcher) return;
        if (focus) launcher.focus();
        else {
          windows.delete(id);
          launcher.close();
        }
      },
      async gpuiVolumeCleanup(id: number) {
        const launcher = windows.get(id);
        try {
          return JSON.stringify((await launcher?.cleanup) ?? null);
        } finally {
          windows.delete(id);
        }
      },
    });
  const pageSize = 256;
  async function yieldPage() {
    const scheduler = (
      globalThis as { scheduler?: { yield?: () => Promise<void> } }
    ).scheduler;
    if (scheduler?.yield) await scheduler.yield();
    else await new Promise<void>((resolve) => setTimeout(resolve, 0));
  }
  const streams = new Map<
    number,
    {
      controller: AbortController;
      frames: AsyncIterator<Frame>;
      pending?: { rows: Resource[]; offset: number };
    }
  >();
  const reads = new Map<number, AbortController>();
  let nextId = 0;
  function gpuiCancel(id: number) {
    reads.get(id)?.abort();
    reads.delete(id);
    const stream = streams.get(id);
    streams.delete(id);
    stream?.controller.abort();
    void stream?.frames.return?.().catch(() => {});
  }
  function guard(event: BeforeUnloadEvent) {
    event.preventDefault();
    event.returnValue = "";
  }
  // One observer for this canvas. Invalidate pending reads even when
  // animation frames are suspended for a background tab.
  let conceal = () => {};
  const visible = () =>
    !signal.aborted && !document.hidden && document.hasFocus();
  window.addEventListener("blur", () => conceal());
  window.addEventListener("pagehide", () => conceal());
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) conceal();
    else if (signal.aborted) expired();
  });
  let startupFailed = false;
  const updateTable = resourceTable();
  function expired() {
    updateTable("");
    if (startupFailed) return;
    conceal();
    window.removeEventListener("beforeunload", guard);
    for (const id of reads.keys()) gpuiCancel(id);
    for (const id of streams.keys()) gpuiCancel(id);
    document.body.replaceChildren("Session ended. Open kubecmdr again.");
    // Unload the WASM heap and detached input handlers, including on history restores.
    if (!child && document.visibilityState !== "hidden") {
      location.replace("/assets/gpui.html?ended=" + mode);
    }
  }
  if (signal.aborted) return expired();
  signal.addEventListener("abort", expired, { once: true });
  window.addEventListener("pageshow", (event) => {
    // A cached sign-in screen may still be waiting for a redirect after Back.
    if (event.persisted && mode === "signedOut") location.reload();
    else if (signal.aborted) expired();
  });
  const commands = new Set([
    "capabilities",
    "sources",
    "projects",
    "clusters",
    "connect",
    "kinds",
    "details",
    "events",
    "disconnect",
  ]);
  if (mode === "localWeb") commands.add("localChoices").add("oidcInfo");
  // A cancelled begin may deliver its attempt ID after a different context
  // connects. Only allow cleanup of IDs issued to this local session.
  const loginAttempts = new Set<string>();
  const setupCommands = new Set([
    "activateAdc",
    "signInStatus",
    "signInCancel",
    "oidcSet",
  ]);
  const savedCommands = new Set([
    "saveConnection",
    "editConnection",
    "removeConnection",
  ]);
  const profileCommands = new Set([
    "forget",
    "oidcBegin",
    "oidcStatus",
    "oidcRetrySave",
  ]);
  const workloads = new Set<string>();
  if (__GPUI_WORKLOAD_ACTIONS__) {
    for (const kind of ["Deployment", "StatefulSet"]) {
      workloads.add("read" + kind + "Scale");
      for (const action of ["Restart", "Scale", "Delete"]) {
        workloads.add("check" + kind + action);
        workloads.add(action.toLowerCase() + kind);
      }
    }
  }
  let forwarding = false;
  // openForward requires the original object issued by the web host.
  const issued = new Map<string, Forward>();
  let connection: string | undefined;
  let revision = 0;
  const shells = __GPUI_POD_SHELLS__ && mode === "localWeb";
  const controls = new Set(["shellInput", "shellResize", "shellClose"]);
  const yaml = new Set([
    "beginYaml",
    "reviewYaml",
    "acceptYamlCurrent",
    "backToYaml",
    "cancelYaml",
    "applyYaml",
  ]);
  let editable = false;
  const panels = mode === "localWeb" ? host.layout : undefined;
  Object.assign(globalThis, {
    gpuiResourceTable(data: string) {
      if (!signal.aborted) updateTable(data);
    },
    gpuiAnnounceFocus(label: string) {
      if (signal.aborted) return;
      const status = document.getElementById("focus-label");
      if (status && status.textContent !== label) status.textContent = label;
    },
    gpuiPanelLayout() {
      if (panels && !signal.aborted) return JSON.stringify(panels.values);
    },
    gpuiSavePanel(name: string, value?: number) {
      if (!panels || signal.aborted) return;
      if (name === "open") {
        if (value === 0 || value === 1) panels.save({ open: value === 1 });
        return;
      }
      if (name !== "sidebar" && name !== "overlay" && name !== "details")
        return;
      if (
        value !== undefined &&
        (!Number.isInteger(value) ||
          value < 1 ||
          value > (name === "details" ? 65535 : 520))
      )
        return;
      panels.save({ [name]: value ?? null });
    },
    // Use the browser host's popup reservation and URL check. Never accept
    // a URL from the view or return the authorization URL to WASM.
    async gpuiStartLogin() {
      const owner = connection;
      if (
        (mode !== "localWeb" && mode !== "signedOut") ||
        signal.aborted ||
        !host.openSignIn
      )
        throw new Error("Unavailable");
      const reply = await host.call({ type: "signInStart" });
      if (reply.type !== "signInStart") throw new Error("Unavailable");
      try {
        if (signal.aborted || owner !== connection)
          throw new Error("Unavailable");
        await host.openSignIn(reply.attempt);
        return reply.attempt.id;
      } catch {
        await host
          .call({ type: "signInCancel", attempt: reply.attempt.id })
          .catch(() => {});
        throw new Error("Unavailable");
      }
    },
    async gpuiOpenForward(owner: string, id: string) {
      const current = issued.get(id);
      if (
        !forwarding ||
        signal.aborted ||
        owner !== connection ||
        !current ||
        !host.openForward
      )
        throw new Error("Unavailable");
      await host.openForward(owner, current);
    },
    gpuiShells: () => shells && !signal.aborted,
    gpuiProtectDraft(active: boolean) {
      if (active && !signal.aborted)
        window.addEventListener("beforeunload", guard);
      else window.removeEventListener("beforeunload", guard);
    },
    gpuiOnConceal(callback: () => void) {
      conceal = callback;
    },
    gpuiSecretVisible: visible,
    gpuiOnCopy(selection: () => string | undefined) {
      // GPUI paints a canvas, so the browser has no DOM range to copy.
      // Resolve the current selection only inside an actual copy gesture.
      window.addEventListener(
        "copy",
        (event) => {
          if (!event.isTrusted || !event.clipboardData || !visible()) return;
          const text = selection();
          if (text === undefined) return;
          event.clipboardData.setData("text/plain", text);
          event.preventDefault();
        },
        { signal },
      );
    },
    async gpuiCopyText(text: string) {
      if (!visible()) throw new Error("Unavailable");
      await navigator.clipboard.writeText(text);
    },
    gpuiTimestamp: formatTimestamp,
    gpuiBeginRead() {
      reads.set(++nextId, new AbortController());
      return nextId;
    },
    async gpuiCall(input: string, id: number, presenceOnly: boolean) {
      const command: Command = JSON.parse(input);
      if (mode === "signedOut") {
        if (command.type === "capabilities") {
          const caps = await host.call(command);
          return JSON.stringify({ ...caps, signedOut: true });
        }
        if (command.type === "sources")
          return JSON.stringify(await host.call(command));
        throw new Error("Sign in first.");
      }
      const volume =
        __GPUI_VOLUME_BROWSER__ &&
        (child
          ? ["claimVolume", "extendVolume", "endVolume"].includes(command.type)
          : !!connection &&
            (command.type === "startVolume" ||
              ((command.type === "inspectVolume" ||
                (mode === "localWeb" &&
                  (command.type === "inspectReleasedVolume" ||
                    command.type === "createVolumePriority"))) &&
                command.object.view.connection === connection)));
      if (child && !volume) throw new Error("Unavailable");
      const reveal =
        command.type === "revealSecret" &&
        !!id &&
        !!connection &&
        command.object.view.connection === connection &&
        visible();
      const edit = __GPUI_YAML_EDITS__ && editable && yaml.has(command.type);
      const workload = workloads.has(command.type);
      const files = __GPUI_POD_FILES__ && command.type === "fileAccess";
      const forward =
        forwarding &&
        (command.type === "startForward"
          ? command.object.view.connection === connection
          : (command.type === "listForwards" ||
              command.type === "stopForward") &&
            command.connection === connection);
      const shell = shells && controls.has(command.type);
      const profile =
        mode === "localWeb"
          ? setupCommands.has(command.type) ||
            (!!connection && savedCommands.has(command.type)) ||
            (!connection && profileCommands.has(command.type)) ||
            (command.type === "oidcCancel" &&
              loginAttempts.has(command.attempt))
          : !connection && command.type === "logout";
      if (
        signal.aborted ||
        (!volume &&
          !commands.has(command.type) &&
          !reveal &&
          !edit &&
          !workload &&
          !profile &&
          !shell &&
          !files &&
          !forward)
      )
        throw new Error("Unavailable");
      const read = reads.get(id);
      if (id && !read) throw new Error("Read cancelled");
      try {
        if (command.type === "connect" || command.type === "disconnect") {
          revision++;
          volumeOwner.abort();
          volumeOwner = new AbortController();
          issued.clear();
          connection = undefined;
          forwarding = false;
        }
        if (forward && command.type !== "listForwards") {
          revision++;
          if (command.type === "stopForward") issued.delete(command.id);
        }
        const before = revision;
        const reply = await host.call(command, read?.signal);
        // webTransport expires the tab synchronously on this acknowledgement.
        // Return just the acknowledgement, never other data from a closed tab.
        if (command.type === "logout" && reply.type === "loggedOut")
          return JSON.stringify({ type: "loggedOut" });
        if (command.type === "oidcBegin" && reply.type === "oidcStarted")
          loginAttempts.add(reply.attempt);
        if (
          command.type === "oidcStatus" &&
          reply.type === "oidcProgress" &&
          reply.complete
        )
          loginAttempts.delete(command.attempt);
        if (before === revision && !signal.aborted) {
          if (command.type === "connect" && reply.type === "connected")
            connection = reply.connection;
          if (
            forward &&
            command.type === "listForwards" &&
            reply.type === "forwards"
          ) {
            issued.clear();
            for (const f of reply.items) issued.set(f.id, f);
          }
          if (
            forward &&
            command.type === "startForward" &&
            reply.type === "forwardStarted"
          )
            issued.set(reply.forward.id, reply.forward);
        }
        if (command.type === "capabilities") {
          forwarding =
            __GPUI_PORT_FORWARDS__ &&
            mode === "localWeb" &&
            !!connection &&
            reply.type === "capabilities" &&
            reply.portForwarding === true;
          if (reply.type === "capabilities") reply.portForwarding = forwarding;
          editable =
            __GPUI_YAML_EDITS__ &&
            reply.type === "capabilities" &&
            reply.yamlEdits === true;
        }
        if (
          signal.aborted ||
          read?.signal.aborted ||
          (reveal && (!visible() || before !== revision))
        )
          throw new Error("Read cancelled");
        // Partial graphs need only a confirmed deletion. Avoid copying
        // unneeded object documents and YAML into WASM for this check.
        return presenceOnly ? "present" : JSON.stringify(reply);
      } catch (error) {
        if (
          volume ||
          profile ||
          command.type === "oidcInfo" ||
          command.type === "connect" ||
          edit ||
          workload ||
          shell ||
          files ||
          forward
        ) {
          const code =
            error &&
            typeof error === "object" &&
            "code" in error &&
            typeof error.code === "string"
              ? error.code
              : "";
          if (
            edit &&
            (command.type === "reviewYaml" || command.type === "applyYaml")
          ) {
            const message =
              error &&
              typeof error === "object" &&
              "message" in error &&
              typeof error.message === "string" &&
              error.message.length <= 256
                ? error.message
                : "";
            throw editError(code, message, command.type === "reviewYaml");
          }
          throw code;
        }
        if (
          presenceOnly &&
          command.type === "details" &&
          !signal.aborted &&
          !read?.signal.aborted &&
          error &&
          typeof error === "object" &&
          "code" in error &&
          error.code === "notFound"
        )
          return "notFound";
        throw error;
      } finally {
        if (command.type === "oidcCancel")
          loginAttempts.delete(command.attempt);
        reads.delete(id);
      }
    },
    gpuiSubscribe(input: string, pages: boolean) {
      if (mode === "signedOut") throw new Error("Sign in first.");
      const request: Subscription = JSON.parse(input);
      if (
        signal.aborted ||
        (child
          ? pages || !["volumeRead", "volumeStatus"].includes(request.type)
          : !(__GPUI_POD_FILES__ && !pages && request.type === "podFiles") &&
            !(shells && !pages && request.type === "podShell") &&
            ![
              "view",
              "namespaces",
              "podLogs",
              "podUsage",
              "clusterInfo",
              "routes",
              "flux",
              "fluxGraph",
              "workloads",
              "podMetrics",
              "podHistory",
              "clusterHistory",
            ].includes(request.type))
      )
        throw new Error("Unavailable");
      const controller = new AbortController();
      const frames = host
        .subscribe(request, controller.signal, pages)
        [Symbol.asyncIterator]();
      streams.set(++nextId, { controller, frames });
      return nextId;
    },
    async gpuiNext(id: number, paging: boolean) {
      const result = await streams
        .get(id)
        ?.frames.next()
        .catch((error: unknown) => {
          const failure = error && typeof error === "object" ? error : {};
          throw JSON.stringify({
            code:
              "code" in failure && typeof failure.code === "string"
                ? failure.code
                : "network",
            retryable: !("retryable" in failure) || failure.retryable !== false,
          });
        });
      if (!result || result.done || signal.aborted || !streams.has(id)) return;
      const frame: Frame = result.value;
      if (!paging) return JSON.stringify(frame);
      const { payload } = frame;
      if (payload.type === "snapshotPage") {
        await yieldPage();
        if (signal.aborted || !streams.has(id)) return;
        return JSON.stringify([0, frame]);
      }
      if (
        payload.type === "change" &&
        payload.change.type === "snapshot" &&
        Array.isArray(payload.change.objects) &&
        payload.change.objects.length > pageSize
      ) {
        const rows = payload.change.objects;
        streams.get(id)!.pending = { rows, offset: 0 };
        // Only the envelope crosses first. Rust requests one page at a time.
        return JSON.stringify([
          rows.length,
          {
            ...frame,
            payload: { ...payload, change: { ...payload.change, objects: [] } },
          },
        ]);
      }
      return JSON.stringify([0, frame]);
    },
    async gpuiReadPage(id: number) {
      // Let navigation and cancellation run between pages. Read the stream
      // after yielding so a cancelled continuation cannot keep the rows alive.
      await yieldPage();
      const stream = streams.get(id);
      if (!stream?.pending || signal.aborted) return;
      const { rows, offset } = stream.pending;
      const page = rows.slice(offset, offset + pageSize);
      stream.pending.offset += page.length;
      if (stream.pending.offset === rows.length) delete stream.pending;
      return JSON.stringify(page);
    },
    gpuiCancel,
  });
  function failed(error: unknown): never {
    // Suppress the normal expiry redirect to avoid a reload loop on a bad build.
    startupFailed = true;
    if (child) {
      child.ticket = "";
      child.release();
    }
    transport?.closeTab?.();
    throw error;
  }
  const { default: init, editError } = await import(
    /* @vite-ignore */ "/assets/gpui-pods.js" as string
  ).catch(failed);
  if (!signal.aborted)
    await Promise.resolve()
      .then(() => init())
      .catch(failed);
}
start().catch(() => {
  document.body.textContent =
    "Could not start the resource explorer. Check browser support and open a fresh launch link.";
});
