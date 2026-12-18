// Desktop capture policy stays independent of CEF so it can be tested headlessly.
pub fn permisos(
    app: &str,
    pagina: &str,
    pide: &str,
    pedidos: u32,
    portal_listo: bool,
) -> Option<u32> {
    // CEF desktop video = 8, desktop audio = 4. Never mix with camera/microphone
    // or grant system audio. The portal, not this callback, selects the monitor.
    if app != "editor-web" || !portal_listo || pedidos & 8 == 0 || pedidos & !12 != 0 {
        return None;
    }
    let pagina = url::Url::parse(pagina).ok()?;
    let pide = url::Url::parse(pide).ok()?;
    let teams = matches!(
        pagina.host_str()?,
        "teams.microsoft.com" | "teams.cloud.microsoft" | "teams.live.com"
    );
    (teams
        && pagina.scheme() == "https"
        && pagina.port().is_none()
        && pagina.origin() == pide.origin())
    .then_some(8)
}

