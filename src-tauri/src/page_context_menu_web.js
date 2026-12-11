(() => {
  // Drift's own context menu, styled like the rest of the chrome.
  // The native WebView2 menu is disabled in Rust; this replaces it for
  // page webviews and extension popup/options pages.
  if (window.__driftContextMenuInstalled) return;
  Object.defineProperty(window, "__driftContextMenuInstalled", { value: true });

  const MENU_ID = "drift-context-menu";
  let menu = null;
  let openTarget = null;

  function ensureStyle() {
    if (document.getElementById("drift-context-menu-style")) return;
    const style = document.createElement("style");
    style.id = "drift-context-menu-style";
    style.textContent = [
      `#${MENU_ID}{position:fixed!important;z-index:2147483647!important;min-width:214px;max-width:min(286px,calc(100vw - 8px));padding:6px!important;border:1px solid #3a3d42!important;border-radius:10px!important;background:#222427!important;color:#eff0f2!important;font:12px/1.45 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif!important;box-shadow:0 12px 32px rgb(0 0 0 / .45)!important;user-select:none!important;box-sizing:border-box!important}`,
      `#${MENU_ID} button{display:flex!important;align-items:center!important;width:100%!important;min-height:31px!important;padding:6px 9px!important;border:0!important;border-radius:6px!important;background:transparent!important;color:#eff0f2!important;font:12px/1.45 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif!important;text-align:left!important;cursor:pointer!important;box-sizing:border-box!important;outline:none!important}`,
      `#${MENU_ID} button:hover:not(:disabled){background:#34373b!important;outline:none!important}`,
      `#${MENU_ID} button:disabled{opacity:.42!important;cursor:default!important}`,
      `#${MENU_ID} .drift-menu-shortcut{margin-left:auto!important;padding-left:18px!important;color:#aaafb6!important;white-space:nowrap!important}`,
      `#${MENU_ID}{animation:drift-menu-in 120ms cubic-bezier(.2,.8,.2,1) both}`,
      `@keyframes drift-menu-in{from{opacity:0;transform:translateY(-3px) scale(.97)}to{opacity:1;transform:scale(1)}}`,
      `@media (prefers-reduced-motion: reduce){#${MENU_ID}{animation:none!important}}`,
    ].join("\n");
    (document.head || document.documentElement).append(style);
  }

  function close(restoreFocus = false) {
    if (!menu) return;
    const el = menu;
    menu = null;
    const target = openTarget;
    openTarget = null;
    el.style.pointerEvents = "none";
    const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    if (reduced || typeof el.animate !== "function") {
      el.remove();
    } else {
      try {
        const anim = el.animate(
          [{ opacity: "1", transform: "scale(1)" }, { opacity: "0", transform: "scale(.97)" }],
          { duration: 120, easing: "cubic-bezier(.5,0,.8,.35)", fill: "forwards" }
        );
        anim.finished.catch(() => {}).finally(() => el.remove());
      } catch {
        el.remove();
      }
    }
    if (restoreFocus && target && target.isConnected && typeof target.focus === "function") {
      target.focus({ preventScroll: true });
    }
  }

  async function copyText(text) {
    try {
      await navigator.clipboard.writeText(text);
      return;
    } catch {
      const area = document.createElement("textarea");
      area.value = text;
      area.style.position = "fixed";
      area.style.opacity = "0";
      document.body?.append(area);
      area.select();
      try { document.execCommand("copy"); } catch { /* clipboard unavailable */ }
      area.remove();
    }
  }

  function downloadFrom(url, name) {
    const fallback = () => window.open(url, "_blank");
    void (async () => {
      try {
        const response = await fetch(url);
        if (!response.ok) throw new Error("download failed");
        const blob = await response.blob();
        const objectUrl = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = objectUrl;
        a.download = name;
        document.body?.append(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(objectUrl), 4000);
      } catch {
        fallback();
      }
    })();
  }

  function fileNameFromUrl(url, fallback) {
    try {
      const name = decodeURIComponent(new URL(url).pathname.split("/").filter(Boolean).pop() || "");
      return name || fallback;
    } catch {
      return fallback;
    }
  }

  function fieldSelection(el) {
    if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA")) {
      const start = el.selectionStart ?? 0;
      const end = el.selectionEnd ?? 0;
      return { text: el.value.slice(start, end), start, end };
    }
    return null;
  }

  function buildItems(target) {
    const element = target instanceof Element ? target : null;
    const link = element?.closest?.("a[href]") || null;
    const image = element?.tagName === "IMG" ? element : element?.closest?.("img") || null;
    const editable = !!element && (element.isContentEditable ||
      element.tagName === "TEXTAREA" ||
      (element.tagName === "INPUT" && !["button", "checkbox", "radio", "file", "range", "color"].includes((element.type || "").toLowerCase())));
    const fieldSel = editable ? fieldSelection(element) : null;
    const pageSelection = String(window.getSelection() || "");
    const items = [];
    const add = (label, action, options = {}) => items.push({ label, action, ...options });

    add("Back", () => history.back(), { shortcut: "Alt+Left arrow", disabled: history.length <= 1 });
    add("Forward", () => history.forward(), { shortcut: "Alt+Right arrow" });
    add("Refresh", () => location.reload(), { shortcut: "Ctrl+R" });

    if (link?.href) {
      const href = link.href;
      add("Open link in new tab", () => window.open(href, "_blank"));
      add("Copy link address", () => { void copyText(href); });
      add("Save link as…", () => downloadFrom(href, fileNameFromUrl(href, "download")));
    }
    if (image) {
      const src = image.currentSrc || image.src;
      if (src) {
        add("Open image in new tab", () => window.open(src, "_blank"));
        add("Copy image address", () => { void copyText(src); });
        add("Save image as…", () => downloadFrom(src, fileNameFromUrl(src, "image")));
      }
    }
    if (editable) {
      const hasFieldSelection = !!fieldSel?.text;
      add("Cut", () => { element.focus(); document.execCommand("cut"); }, { disabled: !hasFieldSelection });
      add("Copy", () => {
        if (fieldSel?.text) { element.focus(); document.execCommand("copy"); }
        else void copyText(fieldSel?.text || "");
      }, { disabled: !hasFieldSelection });
      add("Paste", () => { element.focus(); document.execCommand("paste"); });
      add("Select all", () => { element.focus(); if (typeof element.select === "function") element.select(); else document.execCommand("selectAll"); });
    } else if (pageSelection) {
      add("Copy", () => {
        if (!document.execCommand("copy")) void copyText(pageSelection);
      });
    }

    add("Save page as…", () => {
      const base = (document.title || location.hostname || "page").replace(/[\\/:*?"<>|]/g, "-").trim() || "page";
      downloadFrom(location.href, `${base}.html`);
    });
    add("Print…", () => window.print(), { shortcut: "Ctrl+P" });
    return items;
  }

  function openAt(x, y, target) {
    close();
    ensureStyle();
    openTarget = target;
    menu = document.createElement("div");
    menu.id = MENU_ID;
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", "Context menu");

    const buttons = [];
    for (const item of buildItems(target)) {
      const button = document.createElement("button");
      button.type = "button";
      button.setAttribute("role", "menuitem");
      const label = document.createElement("span");
      label.textContent = item.label;
      button.append(label);
      if (item.shortcut) {
        const shortcut = document.createElement("span");
        shortcut.className = "drift-menu-shortcut";
        shortcut.textContent = item.shortcut;
        button.append(shortcut);
      }
      button.disabled = !!item.disabled;
      button.addEventListener("click", () => {
        close();
        item.action();
      });
      menu.append(button);
      if (!item.disabled) buttons.push(button);
    }

    (document.body || document.documentElement).append(menu);
    const width = menu.offsetWidth;
    const height = menu.offsetHeight;
    const finalLeft = Math.max(4, Math.min(x, window.innerWidth - width - 4));
    const finalTop = Math.max(4, Math.min(y, window.innerHeight - height - 4));
    menu.style.left = `${finalLeft}px`;
    menu.style.top = `${finalTop}px`;
    menu.style.transformOrigin = `${Math.max(0, Math.min(width, x - finalLeft))}px ${Math.max(0, Math.min(height, y - finalTop))}px`;
    buttons[0]?.focus({ preventScroll: true });

    menu.addEventListener("keydown", event => {
      if (event.key === "Escape") {
        event.preventDefault();
        close(true);
      } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const index = buttons.indexOf(document.activeElement);
        const next = event.key === "ArrowDown"
          ? buttons[(index + 1) % buttons.length]
          : buttons[(index - 1 + buttons.length) % buttons.length];
        next?.focus({ preventScroll: true });
      }
    });
  }

  document.addEventListener("contextmenu", event => {
    if (menu && event.target instanceof Node && menu.contains(event.target)) {
      event.preventDefault();
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    openAt(event.clientX, event.clientY, event.target);
  }, true);

  document.addEventListener("pointerdown", event => {
    if (menu && !(event.target instanceof Node && menu.contains(event.target))) close();
  }, true);
  window.addEventListener("blur", () => close());
  window.addEventListener("resize", () => close());
  document.addEventListener("scroll", () => close(), true);
})();
