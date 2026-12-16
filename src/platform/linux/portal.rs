//! Calls to xdg-desktop-portal, the desktop-neutral service for settings, file
//! dialogs and, on Wayland, global shortcuts.

use std::{
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, Proxy},
    message::Type,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

pub const BUS: &str = "org.freedesktop.portal.Desktop";
pub const PATH: &str = "/org/freedesktop/portal/desktop";

pub type Options<'a> = HashMap<&'a str, Value<'a>>;

/// The session bus, shared by everything that is not time-critical.
pub fn bus() -> zbus::Result<Connection> {
    static BUS: OnceLock<Connection> = OnceLock::new();
    if let Some(c) = BUS.get().filter(|c| !c.is_closed()) {
        return Ok(c.clone());
    }
    let c = Connection::session()?;
    Ok(BUS.get_or_init(|| c).clone())
}

pub fn proxy(c: &Connection, interface: &'static str) -> zbus::Result<Proxy<'static>> {
    Proxy::new(c, BUS, PATH, interface)
}

/// A name for a request or session object.
pub fn token() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    format!("mediaflyout_{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Makes a portal request and waits for the user's answer. `None` if they
/// cancelled. `call` gets the token to pass as `handle_token`.
pub fn request(
    c: &Connection,
    call: impl FnOnce(&str) -> zbus::Result<OwnedObjectPath>,
) -> zbus::Result<Option<HashMap<String, OwnedValue>>> {
    let token = token();
    let me = c.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
    let expected = format!("{PATH}/request/{me}/{token}");
    // Listen first: the answer may come before the call returns. Old portals
    // ignore the token, so accept any request object and compare below.
    let rule =
        MatchRule::builder().msg_type(Type::Signal).interface("org.freedesktop.portal.Request")?.member("Response")?.build();
    let answers = MessageIterator::for_match_rule(rule, c, None)?;
    let actual = call(&token)?;
    for m in answers {
        let m = m?;
        let header = m.header();
        let Some(path) = header.path() else { continue };
        if path.as_str() != expected && path.as_str() != actual.as_str() {
            continue;
        }
        let (code, results): (u32, HashMap<String, OwnedValue>) = m.body().deserialize()?;
        return Ok((code == 0).then_some(results));
    }
    Err(zbus::Error::Failure("the desktop portal went away".into()))
}

/// Reads one desktop setting.
pub fn setting(c: &Connection, group: &str, key: &str) -> Option<OwnedValue> {
    let v: OwnedValue = proxy(c, "org.freedesktop.portal.Settings").ok()?.call("Read", &(group, key)).ok()?;
    Some(unwrap(v))
}

/// `Read` wraps its answer in one variant too many.
fn unwrap(v: OwnedValue) -> OwnedValue {
    match &*v {
        Value::Value(inner) => inner.try_to_owned().map(unwrap).unwrap_or(v),
        _ => v,
    }
}
