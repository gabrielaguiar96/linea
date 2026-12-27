//! Who may talk to the bridge: the extension, by the origin its browser gives it, and nobody else on the web. A program of
//! this same user can forge an origin; it can also read all Linea keeps, so it is out of the model (AGENTS.md).

/// The extension has it written in its code, so there is no other. Under the ports a system gives to outgoing connections
/// (`scripts/ports.test.ts`).
pub const BRIDGE_PORT: u16 = 17931;
pub const MAX_BODY_BYTES: usize = 16_384;
/// The extension's id in the Chrome Web Store, and in any Chrome it is loaded in from here: it comes from the public `key` of
/// `extension/manifest.json`, which is the store item's. The Edge store gives its own, which joins it here once there is one.
pub const EXTENSION_ORIGINS: &[&str] = &["chrome-extension://cojppmhjacgllgoflabpgbdegeajbjjk"];

/// What a request says of itself, before its body.
#[derive(Debug, Clone, Copy)]
pub struct Head<'a> {
    pub method: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub content_type: Option<&'a str>,
}

/// The origin to answer to, or the status of the refusal. `host` is the bridge's own address: any other is a name of the
/// web that was made to lead here.
pub fn check(head: &Head, host: &str) -> Result<&'static str, u16> {
    if head.host != Some(host) {
        return Err(403);
    }
    let origin = EXTENSION_ORIGINS.iter().find(|allowed| head.origin == Some(**allowed)).ok_or(403u16)?;
    let json = || head.content_type.and_then(|kind| kind.split(';').next()).is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"));
    // A web page sends JSON nowhere but home without asking first, and only the extension is answered.
    if head.method == "POST" && !json() {
        return Err(415);
    }
    Ok(origin)
}
