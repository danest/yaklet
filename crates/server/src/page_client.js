// yaklet's client for a channel's page (docs/pages.md), served beside its
// files as `.yaklet/page.js`. A page loads it with
//
//   <script src=".yaklet/page.js"></script>
//
// and has `yaklet`: its data (values by key, any JSON, which everyone who
// sees the page sees and can set) and its channel's newest messages, each
// heard as they change. It asks the app showing it (the desktop app's
// view, or the web app, through a port of its own that the web app gives
// it once it's said hello from its own address), which asks yaklet as
// whoever's looking: the page itself holds no key to anything.
(() => {
  if (window.yaklet) return;
  const waiting = new Map();
  const listeners = { data: new Set(), message: new Set() };
  const desktop = window.ipc && typeof window.ipc.postMessage === "function";
  const framed = window.parent !== window;
  let next = 0;
  // On the web: its port, once given, and what's asked before.
  let port = null;
  const queued = [];

  // A question for the app: answered, or refused, within 15 seconds (a
  // request, 25: yaklet gives it 15, and the app its turn).
  const ask = (op, args, wait = 15000) =>
    new Promise((resolve, reject) => {
      if (!desktop && !framed) {
        reject(new Error("This page isn't open in yaklet, so it has no data or channel."));
        return;
      }
      const id = ++next;
      const asked = { yaklet: 1, id, op, args };
      waiting.set(id, { resolve, reject });
      if (desktop) window.ipc.postMessage(JSON.stringify(asked));
      else if (port) port.postMessage(asked);
      else queued.push(asked);
      setTimeout(() => {
        if (waiting.delete(id)) reject(new Error("yaklet didn't answer."));
      }, wait);
    });

  // What the app says: an answer, or news of a change.
  const hear = (said) => {
    if (!said || said.yaklet !== 1) return;
    if (said.id !== undefined) {
      const asked = waiting.get(said.id);
      if (!asked) return;
      waiting.delete(said.id);
      if (said.error) asked.reject(new Error(String(said.error)));
      else asked.resolve(said.result);
      return;
    }
    const heard = listeners[said.event];
    if (!heard) return;
    for (const listener of heard) {
      try {
        listener(said.change);
      } catch (error) {
        console.error(error);
      }
    }
  };
  // On the web: hello, from its own address, and its port in reply.
  if (!desktop && framed) {
    window.addEventListener("message", (event) => {
      const said = event.data;
      if (event.source !== window.parent || !said || said.yaklet !== 1 || !said.port || !event.ports[0]) return;
      port = event.ports[0];
      port.onmessage = (heard) => hear(heard.data);
      for (const asked of queued.splice(0)) port.postMessage(asked);
    });
    // Said again until it's heard: the app may not be listening yet.
    let hellos = 0;
    // The same each time, so the app answers this page's hello once.
    const nonce = Math.random().toString(36).slice(2) + Date.now().toString(36);
    const hello = () => {
      if (port || hellos++ > 20) return;
      window.parent.postMessage({ yaklet: 1, hello: true, from: location.href, nonce }, "*");
      setTimeout(hello, 250);
    };
    hello();
  }
  try {
    Object.defineProperty(window, "__yakletHear", { value: hear });
  } catch {}

  const listen = (kind, listener) => {
    if (typeof listener !== "function") throw new TypeError("A listener is a function.");
    listeners[kind].add(listener);
    return () => listeners[kind].delete(listener);
  };
  const valuesOf = (data) => Object.fromEntries((data ?? []).map((datum) => [datum.key, datum.value]));

  // What came back from a request, as fetch's answer is read.
  const answered = (got) => {
    const text = got.base64 ? atob(got.body) : got.body;
    return Object.freeze({
      status: got.status,
      ok: got.status >= 200 && got.status < 300,
      contentType: got.content_type ?? null,
      location: got.location ?? null,
      text: async () => text,
      json: async () => JSON.parse(text),
    });
  };

  // A request's body, as text: a string, or a form's fields; nothing else
  // (files, bytes), which yaklet doesn't send for a page.
  const textBody = (body) => {
    if (body == null) return undefined;
    if (typeof body === "string") return body;
    if (body instanceof URLSearchParams) return body.toString();
    throw new TypeError("A request's body is text: a string, or URLSearchParams.");
  };

  window.yaklet = Object.freeze({
    /**
     * A request this page was allowed (in its yaklet.json, by an owner or
     * admin), made by yaklet with the vault's secret where the ask says (a
     * header, or a query parameter), which the page never sees. With
     * `secret`, which ask's, if more than one match.
     */
    async fetch(url, init) {
      const options = init || {};
      // As fetch takes them: an object, pairs, or Headers.
      const headers = {};
      new Headers(options.headers || {}).forEach((value, name) => {
        headers[name] = value;
      });
      return answered(
        await ask(
          "fetch",
          {
            url: String(url),
            method: options.method,
            headers,
            body: textBody(options.body),
            secret: options.secret,
          },
          25000,
        ),
      );
    },
    data: Object.freeze({
      /** Every value, as `{key: value}`; or with a key, that one's value (or null). */
      async get(key) {
        const values = valuesOf(await ask("data.get", {}));
        return key === undefined ? values : (values[key] ?? null);
      },
      /** Sets a value (any JSON), for everyone; `null` removes it. */
      set: (key, value) => ask("data.set", { key: String(key), value: value === undefined ? null : value }),
      /** Removes a value, for everyone. */
      remove: (key) => ask("data.set", { key: String(key), value: null }),
      /**
       * Calls `listener({key, value, updated_by, updated_at_ms})` as any value
       * changes; `{resync: true}` after the app was offline, to read them again.
       */
      onChange: (listener) => listen("data", listener),
    }),
    channel: Object.freeze({
      /** The channel's newest messages, oldest first: `[{id, author, text, sent_at_ms}]`. */
      async messages(options) {
        const read = await ask("channel.messages", { limit: options && options.limit });
        if (!read.readable) throw new Error(read.why_not || "This page can't read its channel.");
        return read.messages;
      },
      /**
       * Calls `listener({id, author, text, sent_at_ms, edited})` as each message is
       * said, and again (same id, `edited`) as it's edited (an agent's answer as
       * it's written, say); `{id, deleted: true}` as one's deleted.
       */
      onMessage(listener) {
        const stop = listen("message", listener);
        // The app tells of new messages once it knows the page may read them.
        if (listeners.message.size === 1) ask("channel.listen", {}).catch((error) => console.warn(error.message));
        return stop;
      },
    }),
  });
})();
