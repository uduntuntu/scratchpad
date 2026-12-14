use crate::model::{Output, Rect, Rotation};
use std::error::Error;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

/// Prefer the EDID serial descriptor; fall back to the numeric EDID serial.
/// Vendor and product distinguish identical serials used by different models.
pub fn edid_identity(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 || edid[..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
        return None;
    }
    let vendor = u16::from_be_bytes([edid[8], edid[9]]);
    let product = u16::from_le_bytes([edid[10], edid[11]]);
    let numeric = u32::from_le_bytes(edid[12..16].try_into().ok()?);
    let serial = edid[54..126].chunks_exact(18).find_map(|descriptor| {
        if descriptor[..5] != [0, 0, 0, 0xff, 0] { return None; }
        let value = std::str::from_utf8(&descriptor[5..]).ok()?
            .trim_matches(|c: char| c.is_whitespace() || c == '\0');
        (!value.is_empty()).then(|| value.to_owned())
    }).or_else(|| {
        (numeric != 0 && numeric != u32::MAX).then(|| numeric.to_string())
    })?;
    Some(format!("{vendor:04x}:{product:04x}:{serial}"))
}

/// EDID display product name descriptor (0xfc), independent of the serial.
fn edid_model(edid: &[u8]) -> Option<String> {
    if edid.len() < 128 || edid[..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
        return None;
    }
    edid[54..126].chunks_exact(18).find_map(|descriptor| {
        if descriptor[..5] != [0, 0, 0, 0xfc, 0] { return None; }
        let value = std::str::from_utf8(&descriptor[5..]).ok()?
            .trim_matches(|c: char| c.is_whitespace() || c == '\0');
        (!value.is_empty() && value.chars().all(|c| c.is_ascii_graphic() || c == ' '))
            .then(|| value.to_owned())
    })
}

pub fn query() -> Result<Vec<Output>, Box<dyn Error>> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let version = conn.randr_query_version(1, 5)?.reply()?;
    if (version.major_version, version.minor_version) < (1, 3) {
        return Err("RandR 1.3 or later is required".into());
    }
    let resources = conn.randr_get_screen_resources_current(root)?.reply()?;
    let primary = conn.randr_get_output_primary(root)?.reply()?.output;
    let edid = conn.intern_atom(true, b"EDID")?.reply()?.atom;
    let mut outputs = Vec::new();

    for id in resources.outputs.iter().copied() {
        let info = conn.randr_get_output_info(id, resources.config_timestamp)?.reply()?;
        if u8::from(info.status) != 0 {
            return Err("RandR configuration changed during query; retry".into());
        }
        let name = String::from_utf8(info.name)?;
        let connected = u8::from(info.connection) == 0;
        let (identity, monitor_model) = if connected && edid != 0 {
            let property = conn.randr_get_output_property(
                id, edid, u32::from(AtomEnum::ANY), 0, 256, false, false
            )?.reply()?;
            if property.format == 8 {
                (edid_identity(&property.data), edid_model(&property.data))
            } else { (None, None) }
        } else { (None, None) };
        let preferred = if info.num_preferred > 0 {
            info.modes.first().and_then(|mode| resources.modes.iter()
                .find(|candidate| candidate.id == *mode))
                .map(|mode| (i32::from(mode.width), i32::from(mode.height)))
        } else { None };
        let mut rect = None;
        let mut rotation = Rotation::Normal;
        let mut native_active = false;
        if info.crtc != 0 {
            let crtc = conn.randr_get_crtc_info(info.crtc, resources.config_timestamp)?.reply()?;
            if u8::from(crtc.status) != 0 {
                return Err("RandR CRTC changed during query; retry".into());
            }
            if crtc.mode != 0 {
                rect = Some(Rect {
                    x: i32::from(crtc.x), y: i32::from(crtc.y),
                    width: i32::from(crtc.width), height: i32::from(crtc.height),
                });
                rotation = Rotation::from_randr(u16::from(crtc.rotation))?;
                let transform = conn.randr_get_crtc_transform(info.crtc)?.reply()?.current_transform;
                let identity_transform =
                    transform.matrix11 == 65536 && transform.matrix12 == 0 && transform.matrix13 == 0
                    && transform.matrix21 == 0 && transform.matrix22 == 65536 && transform.matrix23 == 0
                    && transform.matrix31 == 0 && transform.matrix32 == 0 && transform.matrix33 == 65536;
                native_active = identity_transform && preferred.is_some_and(|(w,h)| {
                    resources.modes.iter().any(|mode| mode.id == crtc.mode
                        && i32::from(mode.width) == w && i32::from(mode.height) == h)
                });
            }
        }
        outputs.push(Output { name, identity, monitor_model, connected, primary: id == primary,
            preferred, rect, rotation, native_active });
    }
    Ok(outputs)
}
