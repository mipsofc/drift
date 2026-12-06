(enabled => {
  const id = "drift-page-menu-backdrop";
  const existing = document.getElementById(id);
  if (!enabled) {
    existing?.remove();
    return;
  }
  if (existing || !document.documentElement) return;
  const backdrop = document.createElement("div");
  backdrop.id = id;
  backdrop.setAttribute("aria-hidden", "true");
  for (const [property, value] of Object.entries({
    position: "fixed",
    inset: "0",
    display: "block",
    margin: "0",
    border: "0",
    "z-index": "2147483647",
    "pointer-events": "none",
    "backdrop-filter": "blur(5px)",
    "background-color": "rgb(0 0 0 / .14)",
  })) {
    backdrop.style.setProperty(property, value, "important");
  }
  document.documentElement.append(backdrop);
})
