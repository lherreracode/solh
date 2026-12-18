function escapeHtmlAttr(raw) {
  return raw.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
}

// Coordenadas del frontal sin girar. El mismo grupo gira con el marco;
// el catálogo usa estos elementos y estas medidas sin una segunda silueta.
export function frameHardwareMarkup(profile) {
  if (!profile?.hardware) return "";
  const parts = profile.hardware.map(part => {
    const x = part.zone === "screen"
      ? `calc(var(--native-bezel-left) + var(--native-display-width) * ${part.x / 100})`
      : `${part.x}%`;
    const y = part.zone === "top-bezel"
      ? `calc(var(--native-bezel-top) * ${part.y / 100})`
      : part.zone === "screen"
        ? `calc(var(--native-bezel-top) + var(--native-display-height) * ${part.y / 100} + ${part.offsetY || 0}px)`
        : `${part.y}%`;
    const style = `left:${x};top:${y};width:${part.width}px;height:${part.height}px;`;
    return `<span class="frame-part frame-part-${escapeHtmlAttr(part.kind)}${part.kind === "crease" ? " hinge-line" : ""}" style="${style}">${part.text ? escapeHtmlAttr(part.text) : ""}</span>`;
  }).join("");
  return `<div class="frame-hardware" aria-hidden="true">${parts}</div>`;
}

// Cada línea de devices tiene su propia silueta — no es un bezel genérico
// reciclado. Son formas CSS propias (sin imágenes de terceros, ver la
// licencia de mockups de webmobilefirst.com: prohíbe explícitamente
// incorporar sus PNG en "extensión, aplicación, sitio web, complemento").
export function deviceShape(device) {
  // presets.json trae el campo "shape" explícito por device. Los devices
  // custom (creados a mano en el form) no lo tienen — se infiere un default
  // razonable según si son mobile o no.
  if (device.shape) return device.shape;
  if (device.category === "desktop") return "monitor";
  if (device.category === "tablet") return "tablet";
  return device.mobile ? (device.uaPlatform === "Android" ? "punch-hole" : "home-button") : "monitor";
}

export function deviceHardwareMarkup(shape, apple, profile = null) {
  return `
          ${frameHardwareMarkup(profile)}
          ${profile?.curvedGlass ? '<div class="review-curved-glass" aria-hidden="true"></div>' : ""}
          ${apple?.reviewedFront ? `<div class="iphone-modern-controls" aria-hidden="true"><span class="iphone-modern-power"></span><span class="iphone-modern-volume-up"></span><span class="iphone-modern-volume-down"></span><span class="iphone-modern-${apple.actionButton ? "action" : "mute"}"></span>${apple.cameraControl ? '<span class="iphone-camera-control"></span>' : ""}</div>${shape === "notch" ? '<span class="iphone-notch-camera" aria-hidden="true"></span>' : '<span class="iphone-edge-earpiece" aria-hidden="true"></span>'}` : ""}
          ${["infinix-hot-70", "razr-70-inner"].includes(shape) ? '<div class="review-camera review-camera-center" aria-hidden="true"></div><div class="review-right-controls" aria-hidden="true"><span class="review-volume"></span><span class="review-power"></span></div>' : ""}
          ${shape === "razr-70-inner" ? '<span class="razr-ai-key" aria-hidden="true"></span><div class="razr-crease" aria-hidden="true"></div><div class="razr-hinges" aria-hidden="true"></div>' : ""}
          ${shape === "razr-70-cover" ? '<div class="razr-cover-cameras" aria-hidden="true"><span></span><span></span><i></i></div><span class="razr-cover-hinge" aria-hidden="true"></span>' : ""}
          ${shape === "honor-8x" ? '<div class="honor8x-notch" aria-hidden="true"><span></span><i></i></div><div class="review-right-controls" aria-hidden="true"><span class="review-volume"></span><span class="review-power"></span></div>' : ""}
          ${["ipad-mini-6", "ipad-pro-11"].includes(shape) ? '<span class="bezel-camera" aria-hidden="true"></span><div class="ipad-controls" aria-hidden="true"><span class="ipad-power"></span><span class="ipad-volume-up"></span><span class="ipad-volume-down"></span></div>' : ""}
          ${["galaxy-tab-s7", "galaxy-tab-s8"].includes(shape) ? '<span class="tab-edge-camera" aria-hidden="true"></span><div class="tab-controls" aria-hidden="true"><span class="tab-power"></span><span class="tab-volume"></span></div>' : ""}
          ${shape === "apple-watch-series6" ? '<span class="watch6-crown" aria-hidden="true"></span><span class="watch6-side-button" aria-hidden="true"></span>' : ""}
          ${shape === "macbook-neo-2026" ? '<span class="bezel-camera" aria-hidden="true"></span>' : ""}
          ${shape === "sonoff-nspanel-pro" ? '<span class="panel-light-sensor" aria-hidden="true"></span>' : ""}
          ${shape === "notch" ? '<div class="notch"></div>' : ""}
          ${shape === "dynamic-island" ? '<div class="dynamic-island"></div>' : ""}
          ${shape === "home-button" ? (apple ? '<div class="apple-top-hardware" aria-hidden="true"><span class="earpiece"></span><span class="apple-camera"></span><span class="apple-sensor"></span></div>' : '<div class="earpiece"></div>') : ""}
          ${apple && !apple.reviewedFront ? (["iphone-5", "iphone-5s", "iphone-5c", "iphone-se-2016"].includes(apple.variant) ? '<div class="apple-side-controls iphone5-controls" aria-hidden="true"><span class="iphone5-mute"></span><span class="iphone5-volume-up"></span><span class="iphone5-volume-down"></span><span class="iphone5-sleep"></span></div>' : '<div class="apple-side-controls" aria-hidden="true"></div>') : ""}
          ${["galaxy-s7", "galaxy-s7-edge", "galaxy-s6", "galaxy-s6-edge"].includes(shape) ? '<div class="s7-top-hardware" aria-hidden="true"><span class="s7-sensors"></span><span class="s7-speaker"></span><span class="s7-camera"></span><span class="s7-brand">SAMSUNG</span></div><div class="s7-side-controls" aria-hidden="true"><span class="s7-volume-up"></span><span class="s7-volume-down"></span><span class="s7-power"></span></div>' : ""}
          ${shape === "galaxy-j4" ? '<div class="j4-top-hardware" aria-hidden="true"><span class="j4-camera"></span><span class="j4-speaker"></span><span class="j4-sensor"></span><span class="j4-flash"></span><span class="j4-brand">SAMSUNG</span></div><div class="j4-side-controls" aria-hidden="true"></div>' : ""}
          ${["galaxy-j6", "galaxy-j8"].includes(shape) ? '<div class="j6-top-hardware" aria-hidden="true"><span class="j6-camera"></span><span class="j6-speaker"></span><span class="j6-sensor"></span><span class="j6-flash"></span></div><div class="j6-side-controls" aria-hidden="true"><span class="j6-volume-up"></span><span class="j6-volume-down"></span><span class="j6-power"></span></div>' : ""}
          ${["galaxy-note8", "galaxy-note9", "galaxy-s8", "galaxy-s8-plus", "galaxy-s9", "galaxy-s9-plus"].includes(shape) ? '<div class="note9-top-hardware" aria-hidden="true"><span class="note9-left-lens"></span><span class="note9-sensors"></span><span class="note9-speaker"></span><span class="note9-right-lens"></span><span class="note9-led"></span></div><div class="note9-side-controls" aria-hidden="true"><span class="note9-volume"></span><span class="note9-bixby"></span><span class="note9-power"></span></div>' : ""}
          ${shape === "punch-hole" ? '<div class="punch-hole"></div>' : ""}
          ${["pixel-4a", "pixel-5"].includes(shape) ? '<div class="pixel-4a-camera" aria-hidden="true"></div><div class="pixel-4a-controls" aria-hidden="true"><span class="pixel-4a-power"></span><span class="pixel-4a-volume"></span></div>' : ""}
          ${["pixel-3a", "pixel-3a-xl", "pixel-4", "pixel-4-xl"].includes(shape) ? '<div class="pixel-3a-top-hardware" aria-hidden="true"><span class="pixel-3a-camera"></span><span class="pixel-3a-earpiece"></span></div><div class="pixel-4a-controls" aria-hidden="true"><span class="pixel-4a-power"></span><span class="pixel-4a-volume"></span></div>' : ""}
          ${["pixel-original", "pixel-original-xl"].includes(shape) ? '<div class="pixel-3a-top-hardware" aria-hidden="true"><span class="pixel-3a-camera"></span><span class="pixel-3a-earpiece"></span><span class="pixel-original-sensor"></span></div><div class="pixel-4a-controls" aria-hidden="true"><span class="pixel-4a-power"></span><span class="pixel-4a-volume"></span></div>' : ""}
          ${["pixel-2", "pixel-2-xl"].includes(shape) ? '<div class="pixel-3a-top-hardware" aria-hidden="true"><span class="pixel-3a-camera"></span><span class="pixel-3a-earpiece"></span></div><div class="pixel-3-xl-speaker" aria-hidden="true"></div><div class="pixel-4a-controls" aria-hidden="true"><span class="pixel-4a-power"></span><span class="pixel-4a-volume"></span></div>' : ""}
          ${shape === "pixel-3" ? '<div class="pixel-3a-top-hardware" aria-hidden="true"><span class="pixel-3a-camera"></span><span class="pixel-3a-camera pixel-3-second-camera"></span><span class="pixel-3a-earpiece"></span></div><div class="pixel-3-xl-speaker" aria-hidden="true"></div><div class="pixel-4a-controls" aria-hidden="true"><span class="pixel-4a-power"></span><span class="pixel-4a-volume"></span></div>' : ""}
          ${shape === "pixel-3-xl" ? '<div class="pixel-3-xl-notch" aria-hidden="true"><svg viewBox="0 0 160 52"><path d="M0 0h160c-14 0-14 8-14 20v9c0 15-8 23-23 23H37c-15 0-23-8-23-23v-9C14 8 14 0 0 0Z"/></svg><span class="pixel-3-xl-lens"></span><span class="pixel-3-xl-lens"></span><span class="pixel-3-xl-earpiece"></span></div><div class="pixel-3-xl-speaker" aria-hidden="true"></div><div class="pixel-4a-controls" aria-hidden="true"><span class="pixel-4a-power"></span><span class="pixel-4a-volume"></span></div>' : ""}
          ${["huawei-y9-prime", "huawei-y9s"].includes(shape) ? '<div class="p30-pro-controls" aria-hidden="true"><span class="p30-pro-volume"></span><span class="p30-pro-power"></span></div>' : ""}
          ${["redmi-note-8", "redmi-note-8-pro"].includes(shape) ? '<svg class="redmi-dot-drop" viewBox="0 0 56 26" aria-hidden="true"><path d="M0 0h56c-13 0-14 4-18 11-3 6-5 15-10 15S21 17 18 11C14 4 13 0 0 0Z"/><circle cx="28" cy="10" r="4"/></svg><div class="redmi-side-controls" aria-hidden="true"><span class="redmi-volume"></span><span class="redmi-power"></span></div>' : ""}
          ${shape === "redmi-note-7" ? '<svg class="redmi-dot-drop" viewBox="0 0 40 26" aria-hidden="true"><path d="M0 0h40c-8 0-8 5-9 11-1 9-5 15-11 15S10 20 9 11C8 5 8 0 0 0Z"/><circle cx="20" cy="10" r="4"/></svg><div class="redmi-side-controls" aria-hidden="true"><span class="redmi-volume"></span><span class="redmi-power"></span></div>' : ""}
          ${shape === "oneplus-nord-reference" ? '<div class="oneplus-camera" aria-hidden="true"></div><div class="nord-reference-controls" aria-hidden="true"><span class="nord-reference-volume"></span><span class="nord-reference-power"></span></div>' : ""}
          ${["surface-duo-open", "surface-duo-single"].includes(shape) ? `${shape === "surface-duo-open" ? '<div class="surface-duo-panel-rims" aria-hidden="true"></div><div class="hinge-line surface-duo-gap" aria-hidden="true"></div><div class="surface-duo-hinges" aria-hidden="true"><span></span><span></span></div>' : ""}<div class="surface-duo-top-hardware" aria-hidden="true"><span class="surface-duo-earpiece"></span><span class="surface-duo-camera"></span><span class="surface-duo-flash"></span></div><div class="surface-duo-controls" aria-hidden="true"><span class="surface-duo-volume"></span><span class="surface-duo-power"></span></div>` : ""}
          ${shape === "lg-g5" ? '<div class="lg-g5-top-hardware" aria-hidden="true"><span class="lg-g5-camera"></span><span class="lg-g5-sensor"></span><span class="lg-g5-earpiece"></span></div><div class="lg-g5-chin" aria-hidden="true"><span class="lg-g5-brand">LG</span></div><span class="lg-g5-volume" aria-hidden="true"></span>' : ""}
          ${shape === "sony-xperia-xz" ? '<div class="xperia-xz-top-hardware" aria-hidden="true"><span class="xperia-xz-speaker"></span><span class="xperia-xz-camera"></span><span class="xperia-xz-brand">SONY</span><span class="xperia-xz-sensor"></span></div><span class="xperia-xz-bottom-speaker" aria-hidden="true"></span><div class="xperia-xz-controls" aria-hidden="true"><span class="xperia-xz-power"></span><span class="xperia-xz-volume"></span><span class="xperia-xz-shutter"></span></div>' : ""}
          ${shape === "htc-desire-628" ? '<div class="htc-628-top-hardware" aria-hidden="true"><span class="htc-628-speaker"></span><span class="htc-628-camera"></span><span class="htc-628-sensor"></span></div><div class="htc-628-bottom-hardware" aria-hidden="true"><span class="htc-628-brand">htc</span><span class="htc-628-speaker"></span></div><div class="htc-628-controls" aria-hidden="true"><span class="htc-628-volume"></span><span class="htc-628-power"></span><span class="htc-628-card-cover"></span></div>' : ""}
          ${shape === "honor-9x" ? '<div class="honor-side-controls" aria-hidden="true"><span class="honor-volume"></span><span class="honor-power"></span></div>' : ""}
          ${shape === "moto-e5-plus" ? '<div class="moto-e5-top-hardware" aria-hidden="true"><span class="moto-e5-camera"></span><span class="moto-e5-earpiece"></span><span class="moto-e5-flash"></span></div><span class="moto-e5-brand" aria-hidden="true">motorola</span><div class="moto-e5-controls" aria-hidden="true"><span class="moto-e5-volume"></span><span class="moto-e5-power"></span></div>' : ""}
          ${["oneplus-7t-pro", "oneplus-7-pro"].includes(shape) ? '<div class="oneplus-curved-glass" aria-hidden="true"></div><div class="oneplus-side-controls" aria-hidden="true"><span class="oneplus-volume"></span><span class="oneplus-alert-slider"></span><span class="oneplus-power"></span></div>' : ""}
          ${["oneplus-7t", "oneplus-6t", "oneplus-7"].includes(shape) ? '<svg class="oneplus-7t-notch" viewBox="0 0 56 24" aria-hidden="true"><path d="M0 0h56c-12 0-14 3-18 9-4 7-5 15-10 15S22 16 18 9C14 3 12 0 0 0Z"/><circle cx="28" cy="9" r="4"/></svg><div class="oneplus-side-controls" aria-hidden="true"><span class="oneplus-volume"></span><span class="oneplus-alert-slider"></span><span class="oneplus-power"></span></div>' : ""}
          ${["oneplus-8", "oneplus-8-pro", "oneplus-8t", "oneplus-nord-2"].includes(shape) ? `<div class="oneplus-camera" aria-hidden="true"></div>${["oneplus-8", "oneplus-8-pro"].includes(shape) ? '<div class="oneplus-curved-glass" aria-hidden="true"></div>' : ""}<div class="oneplus-side-controls" aria-hidden="true"><span class="oneplus-volume"></span><span class="oneplus-alert-slider"></span><span class="oneplus-power"></span></div>` : ""}
          ${["xiaomi-12", "huawei-nova-7i", "huawei-mate-20-pro", "huawei-mate-30-pro"].includes(shape) ? `${["xiaomi-12", "huawei-nova-7i"].includes(shape) ? `<div class="review-camera ${shape === "xiaomi-12" ? "review-camera-center" : "review-camera-left"}" aria-hidden="true"></div>` : `<div class="mate-notch" aria-hidden="true">${shape === "huawei-mate-20-pro" ? '<span class="mate-front-camera"></span><span class="mate-earpiece"></span>' : ""}</div>`}<div class="review-right-controls" aria-hidden="true">${shape === "huawei-mate-30-pro" ? "" : '<span class="review-volume"></span>'}<span class="review-power"></span></div>${["xiaomi-12", "huawei-mate-20-pro", "huawei-mate-30-pro"].includes(shape) ? '<div class="review-curved-glass" aria-hidden="true"></div>' : ""}` : ""}
          ${shape === "oppo-find-x3-pro" ? '<div class="review-camera review-camera-left" aria-hidden="true"></div><div class="review-curved-glass" aria-hidden="true"></div><div class="find-x3-controls" aria-hidden="true"><span class="find-x3-volume-up"></span><span class="find-x3-volume-down"></span><span class="find-x3-power"></span></div>' : ""}
          ${shape === "huawei-p30-pro" ? '<svg class="p30-pro-notch" viewBox="0 0 36 24" aria-hidden="true"><path d="M0 0h36c-5 0-4 6-6 12-2 7-6 12-12 12S8 19 6 12C4 6 5 0 0 0Z"/><circle cx="18" cy="10" r="4"/></svg><div class="p30-pro-curved-glass" aria-hidden="true"></div><div class="p30-pro-controls" aria-hidden="true"><span class="p30-pro-volume"></span><span class="p30-pro-power"></span></div>' : ""}
          ${shape === "galaxy-a17" ? '<div class="infinity-u" aria-hidden="true"></div>' : ""}
          ${["galaxy-a50", "galaxy-a30", "galaxy-a70s", "galaxy-a50s"].includes(shape) ? '<svg class="a50-notch" viewBox="0 0 40 28" aria-hidden="true"><path d="M0 0h40c-7 0-8 4-9 10-1 10-4 15-11 15S10 20 9 10C8 4 7 0 0 0Z"/><circle cx="20" cy="12" r="5"/></svg><div class="a50-side-controls" aria-hidden="true"><span class="a50-volume"></span><span class="a50-power"></span></div>' : ""}
          ${shape === "galaxy-z-flip" ? '<div class="flip-crease" aria-hidden="true"></div><div class="flip-camera" aria-hidden="true"></div>' : ""}
          ${shape === "galaxy-fold-inner" ? '<div class="hinge-line" aria-hidden="true"></div><div class="fold-inner-cutout" aria-hidden="true"><span class="fold-lens"></span><span class="fold-lens"></span><span class="fold-sensor"></span></div>' : ""}
          ${shape === "galaxy-fold-cover" ? '<div class="fold-cover-hardware" aria-hidden="true"><span class="fold-cover-earpiece"></span><span class="fold-cover-camera"></span></div>' : ""}
          ${shape === "galaxy-fold2-inner" ? '<div class="hinge-line" aria-hidden="true"></div><div class="fold2-camera" aria-hidden="true"></div>' : ""}
          ${shape === "galaxy-fold2-cover" ? '<div class="fold2-camera" aria-hidden="true"></div>' : ""}
          ${shape === "galaxy-a12" ? '<svg class="infinity-v" viewBox="0 0 32 18" aria-hidden="true"><path d="M0 0h32c-6 0-7 4-9 8-2 4-3 7-7 7s-5-3-7-7C7 4 6 0 0 0Z"/><circle cx="16" cy="6.5" r="3"/></svg><div class="a12-controls" aria-hidden="true"><span class="a12-volume"></span><span class="a12-power"></span></div>' : ""}
          ${shape === "galaxy-s22-ultra" ? '<div class="s22-ultra-camera" aria-hidden="true"></div><div class="s22-ultra-side-controls" aria-hidden="true"><span class="s22-ultra-volume"></span><span class="s22-ultra-power"></span></div>' : ""}
          ${shape === "galaxy-s26-ultra" ? '<div class="s26-ultra-camera" aria-hidden="true"></div><div class="s26-ultra-side-controls" aria-hidden="true"><span class="s26-ultra-volume"></span><span class="s26-ultra-power"></span></div>' : ""}
          ${["galaxy-s24-ultra", "galaxy-z-flip3", "galaxy-note20", "galaxy-note20-ultra"].includes(shape) ? '<div class="samsung-center-camera" aria-hidden="true"></div><div class="samsung-right-controls" aria-hidden="true"><span class="samsung-volume"></span><span class="samsung-power"></span></div>' : ""}
          ${["galaxy-note10", "galaxy-note10-plus"].includes(shape) ? '<div class="samsung-center-camera" aria-hidden="true"></div><div class="note10-controls" aria-hidden="true"><span class="note10-volume"></span><span class="note10-power"></span></div>' : ""}
          ${shape === "galaxy-z-flip3" ? '<div class="flip-crease" aria-hidden="true"></div>' : ""}
          ${shape === "galaxy-z-flip3-cover" ? '<div class="flip3-cover-hardware" aria-hidden="true"><span class="flip3-cover-lens"></span><span class="flip3-cover-lens"></span><span class="flip3-cover-flash"></span><span class="flip3-cover-power"></span></div><div class="flip3-cover-hinge" aria-hidden="true"></div>' : ""}
          ${shape === "galaxy-s10" || shape === "galaxy-s10-plus" ? `${shape === "galaxy-s10-plus" ? '<div class="s10-camera s10-plus-camera" aria-hidden="true"><span></span><span></span></div>' : '<div class="s10-camera" aria-hidden="true"></div>'}<div class="s10-side-controls" aria-hidden="true"><span class="s10-volume"></span><span class="s10-bixby"></span><span class="s10-power"></span></div>` : ""}
          ${shape === "tablet" ? '<div class="camera-dot"></div>' : ""}
          ${shape === "foldable" ? (apple ? `${apple.unfolded ? '<div class="hinge-line"></div>' : ""}${apple.underDisplayCamera ? "" : apple.family === "duo" ? '<div class="duo-outer-camera" aria-hidden="true"></div>' : '<div class="dynamic-island"></div>'}` : '<div class="hinge-line"></div><div class="punch-hole"></div>') : ""}
          ${shape === "watch" ? '<div class="crown"></div>' : ""}
  `;
}

// Reloj realista en la barra de estado del mockup — es la única pieza de
// "browser chrome" que queda adentro del device: la URL vive solo en la
// barra superior global, no se duplica por device.
export function statusBarMarkup(compact = false, classic = false) {
  const time = new Date().toLocaleTimeString("es-AR", { hour: "numeric", minute: "2-digit", ...(compact ? { hour12: false } : {}) });
  if (classic) return `<div class="status-bar status-bar-classic"><span class="status-classic-left"><svg viewBox="0 0 16 12" aria-label="Señal"><path d="M1 11V8h2v3zm4 0V6h2v5zm4 0V3h2v8zm4 0V0h2v11z" fill="currentColor"/></svg><svg viewBox="0 0 18 12" aria-label="Wifi"><path d="M1 4a12 12 0 0 1 16 0M4 7a8 8 0 0 1 10 0M7 10a3 3 0 0 1 4 0" fill="none" stroke="currentColor" stroke-width="2"/></svg></span><span class="status-classic-time">${time}</span><span class="status-classic-right"><svg viewBox="0 0 25 12" aria-label="Batería"><rect x="1" y="1" width="20" height="10" rx="2" fill="none" stroke="currentColor"/><rect x="3" y="3" width="16" height="6" rx="1" fill="currentColor"/><path d="M23 4v4" stroke="currentColor" stroke-width="2"/></svg></span></div>`;
  return `<div class="status-bar"><span>${time}</span><span class="status-indicators"><svg viewBox="0 0 16 12" aria-label="Señal"><path d="M1 11V8h2v3zm4 0V6h2v5zm4 0V3h2v8zm4 0V0h2v11z" fill="currentColor"/></svg><svg viewBox="0 0 18 12" aria-label="Wifi"><path d="M1 4a12 12 0 0 1 16 0M4 7a8 8 0 0 1 10 0M7 10a3 3 0 0 1 4 0" fill="none" stroke="currentColor" stroke-width="2"/></svg><svg viewBox="0 0 25 12" aria-label="Batería"><rect x="1" y="1" width="20" height="10" rx="2" fill="none" stroke="currentColor"/><rect x="3" y="3" width="16" height="6" rx="1" fill="currentColor"/><path d="M23 4v4" stroke="currentColor" stroke-width="2"/></svg></span></div>`;
}

