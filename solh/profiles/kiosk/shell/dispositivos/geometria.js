// Los presets describen la pantalla lógica completa, no el viewport de Safari.
// El marco reserva sus zonas del sistema sin sumarlas al alto de la pantalla.
// Las siluetas son aproximaciones CSS; no representan planos de fabricación.
export function deviceGeometry(catalogo, device, rotated = false, pwaMode = false) {
  const { specialFrames, appleFrames, samsungFrames, googleFrames, huaweiFrames, xiaomiFrames, oppoFrames, oneplusFrames, motorolaFrames, honorFrames, htcFrames, sonyFrames, lgFrames, microsoftFrames } = catalogo;
  const screenWidth = rotated ? device.height : device.width;
  const screenHeight = rotated ? device.width : device.height;
  const profileId = device.frameProfileId || device.id;
  const samsung = device.brand === "Samsung" && (device.category === "phone" || device.category === "tablet") ? samsungFrames[profileId] : null;
  const google = device.brand === "Google" && (device.category === "phone" || device.category === "tablet") ? googleFrames[profileId] : null;
  const huawei = device.brand === "Huawei" && device.category === "phone" ? huaweiFrames[profileId] : null;
  const xiaomi = device.brand === "Xiaomi" && device.category === "phone" ? xiaomiFrames[profileId] : null;
  const oneplus = device.brand === "OnePlus" && device.category === "phone" ? oneplusFrames[profileId] : null;
  const motorola = device.brand === "Motorola" && device.category === "phone" ? motorolaFrames[profileId] : null;
  const honor = device.brand === "Honor" && device.category === "phone" ? honorFrames[profileId] : null;
  const htc = device.brand === "HTC" && device.category === "phone" ? htcFrames[profileId] : null;
  const sony = device.brand === "Sony" && device.category === "phone" ? sonyFrames[profileId] : null;
  const lg = device.brand === "LG" && device.category === "phone" ? lgFrames[profileId] : null;
  const microsoft = device.brand === "Microsoft" && (device.category === "phone" || device.category === "tablet") ? microsoftFrames[profileId] : null;
  const oppo = device.brand === "OPPO" && device.category === "phone" ? oppoFrames[profileId] : null;
  const candidate = specialFrames[profileId];
  const special = candidate?.brand === device.brand && candidate?.category === device.category ? candidate : null;
  const profile = special || samsung || google || huawei || xiaomi || oneplus || motorola || honor || htc || sony || lg || microsoft || oppo;
  if (profile) {
    const pixelsPerMm = Math.hypot(device.width, device.height) / (profile.diagonalMm || profile.diagonalInches * 25.4);
    // Ajuste visual del marco frontal; no altera la pantalla ni sus barras.
    const bezelScale = profile.bezelScale ?? 1;
    const bezelX = profile.bezelX ?? Math.max(4, (profile.bodyWidthMm * pixelsPerMm - device.width) / 2 * bezelScale);
    const bezelY = profile.bezelY ?? Math.max(4, (profile.bodyHeightMm * pixelsPerMm - device.height) / 2 * bezelScale);
    // La cubierta del Flip3 desplaza el panel hacia un lateral del cuerpo.
    const bezelLeft = bezelX * (profile.leftBezelRatio ?? 1);
    const bezelRight = 2 * bezelX - bezelLeft;
    const bezelTop = bezelY * (profile.topBezelRatio ?? 1);
    const bezelBottom = 2 * bezelY - bezelTop;
    const bottom = profile.navigation || 0;
    const top = rotated ? (profile.landscapeStatus ?? profile.status) : profile.status;
    const left = rotated && profile.sideCutout ? profile.status : 0;
    const values = {
      "display-width": screenWidth, "display-height": screenHeight,
      "bezel-x": rotated ? bezelY : bezelX, "bezel-y": rotated ? bezelX : bezelY,
      "bezel-top": rotated ? bezelRight : bezelTop, "bezel-right": rotated ? bezelBottom : bezelRight,
      "bezel-bottom": rotated ? bezelLeft : bezelBottom, "bezel-left": rotated ? bezelTop : bezelLeft,
      "hardware-bezel": bezelY, "shell-radius": profile.shellRadius,
      "safe-top": top, "safe-bottom": bottom, "safe-left": left,
      "screen-radius": profile.screenRadius || 0,
      "cutout-width": profile.cutoutWidth || 0, "cutout-height": profile.cutoutHeight || 0,
      "panel-gap": profile.panelGap || 0,
      "stand-depth": profile.standDepth || 0
    };
    Object.assign(values, {
      "native-shell-width": device.width + bezelLeft + bezelRight,
      "native-shell-height": device.height + bezelTop + bezelBottom,
      "native-display-width": device.width, "native-display-height": device.height,
      "native-bezel-left": bezelLeft, "native-bezel-top": bezelTop
    });
    return {
      screenWidth, screenHeight, top, bottom, profile, apple: null, samsung, google, huawei, xiaomi, oneplus, motorola, honor, htc, sony, lg, microsoft, oppo, special,
      device: { ...device, width: screenWidth - left, height: screenHeight - top - bottom, screenWidth, screenHeight, orientationAngle: rotated ? 90 : 0, pwaMode },
      classes: special ? " special-frame" : samsung ? " samsung-frame" : google ? " google-frame" : huawei ? " huawei-frame" : xiaomi ? " xiaomi-frame" : oneplus ? " oneplus-frame" : motorola ? " motorola-frame" : honor ? " honor-frame" : htc ? " htc-frame" : sony ? " sony-frame" : lg ? " lg-frame" : oppo ? " oppo-frame" : " microsoft-frame",
      style: Object.entries(values).map(([key, value]) => `--${key}:${Math.round(value * 100) / 100}px`).join(";") + ";"
    };
  }
  const model = appleFrames.devices[profileId];
  if (!model && device.screenView) {
    const top = device.systemBars === false ? 0 : 32;
    const bottom = device.systemBars === false ? 0 : 48;
    return {
      screenWidth, screenHeight, top, bottom, apple: null,
      device: { ...device, width: screenWidth, height: screenHeight - top - bottom, screenWidth, screenHeight, orientationAngle: rotated ? 90 : 0, pwaMode },
      classes: " alternate-display-frame",
      style: `--display-height:${screenHeight}px;--safe-top:${top}px;--safe-bottom:${bottom}px;`
    };
  }
  if (!model || device.brand !== "Apple" || device.category !== "phone") {
    return { device: { ...device, width: screenWidth, height: screenHeight, pwaMode }, screenWidth, screenHeight, apple: null, style: "", classes: "" };
  }
  const frame = { ...appleFrames.families[model.family], ...model };
  const pixelsPerMm = Math.hypot(device.width, device.height) / (frame.diagonalInches * 25.4);
  const bezelX = Math.max(4, (frame.bodyWidthMm * pixelsPerMm - device.width) / 2);
  const bezelY = Math.max(4, (frame.bodyHeightMm * pixelsPerMm - device.height) / 2);
  const duo = frame.family === "duo";
  const top = duo ? frame.status : (rotated ? 0 : frame.status);
  const bottom = frame.home ? 0 : (rotated && !duo ? 21 : 34);
  const left = duo ? 0 : (rotated && !frame.home ? frame.status : 0);
  const right = !duo && rotated && !frame.home ? frame.status : 0;
  const values = {
    "display-width": screenWidth, "display-height": screenHeight,
    "bezel-x": rotated ? bezelY : bezelX, "bezel-y": rotated ? bezelX : bezelY,
    "hardware-bezel": bezelY, "shell-radius": frame.shellRadius,
    "screen-radius": frame.screenRadius,
    "hinge-radius": frame.hingeRadius ?? frame.shellRadius,
    "hinge-screen-radius": frame.hingeScreenRadius ?? frame.screenRadius,
    "safe-top": top, "safe-bottom": bottom, "safe-left": left, "safe-right": right,
    "cutout-width": frame.cutoutWidth || 0, "cutout-height": frame.cutoutHeight || 0,
    "cutout-top": frame.cutoutTop || 0,
    "home-size": frame.homeSize ?? (device.width <= 320 ? 43 : 50)
  };
  return {
    screenWidth, screenHeight, top, bottom, apple: frame,
    device: { ...device, width: screenWidth - left - right, height: screenHeight - top - bottom, screenWidth, screenHeight, orientationAngle: rotated ? 90 : 0, pwaMode },
    classes: ` apple-frame apple-${frame.family}${frame.variant ? ` apple-model-${frame.variant}` : ""}${frame.homeEmblem ? " apple-home-emblem" : ""}${frame.unfolded ? " apple-unfolded" : ""}`,
    style: Object.entries(values).map(([key, value]) => `--${key}:${Math.round(value * 100) / 100}px`).join(";") + `;--frame-edge:${frame.edge};`
  };
}
