//! Turns a Windows icon file (.ico) into a resource file (.res) that the linker puts inside the program, so Explorer and the task bar
//! show the icon. Used by `build.rs` and by `tests/windows_icon.rs`, which is why it is a plain file with no crate paths.
//!
//! A .res file is a row of resources: each has a 32 byte header (sizes, kind, id, flags) and its data, padded to 4 bytes.
//! An icon needs one RT_ICON resource per picture and one RT_GROUP_ICON resource that lists them.

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// What rc.exe uses for icons: movable, pure, discardable.
const MEMORY_FLAGS: u16 = 0x1030;
const LANGUAGE_EN_US: u16 = 0x0409;
const HEADER_SIZE: u32 = 32;

pub fn res_from_ico(ico: &[u8]) -> Result<Vec<u8>, String> {
    let word = |at: usize| -> Result<u16, String> {
        ico.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(|| "the icon file ends too early".to_string())
    };
    let long = |at: usize| -> Result<u32, String> {
        ico.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| "the icon file ends too early".to_string())
    };
    if word(0)? != 0 || word(2)? != 1 {
        return Err("the file is not an icon (.ico) file".to_string());
    }
    let count = word(4)? as usize;
    if count == 0 {
        return Err("the icon file has no pictures".to_string());
    }
    let mut out = Vec::new();
    // every .res file starts with an empty resource
    resource_header(&mut out, 0, 0, 0);
    let mut group = Vec::new();
    group.extend_from_slice(&[0, 0, 1, 0]);
    group.extend_from_slice(&(count as u16).to_le_bytes());
    for i in 0..count {
        let at = 6 + 16 * i;
        let size = long(at + 8)? as usize;
        let offset = long(at + 12)? as usize;
        let data = offset.checked_add(size).and_then(|end| ico.get(offset..end)).filter(|d| !d.is_empty());
        let data = data.ok_or_else(|| format!("picture {} of the icon file lies outside the file", i + 1))?;
        let id = (i + 1) as u16;
        resource(&mut out, RT_ICON, id, data);
        // width, height, colours, reserved, planes, bits per pixel are copied; the offset becomes the id
        group.extend_from_slice(&ico[at..at + 4]);
        group.extend_from_slice(&ico[at + 4..at + 8]);
        group.extend_from_slice(&(size as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    // id 1: Explorer shows the first group icon
    resource(&mut out, RT_GROUP_ICON, 1, &group);
    Ok(out)
}

fn resource_header(out: &mut Vec<u8>, kind: u16, id: u16, data_len: usize) {
    out.extend_from_slice(&(data_len as u32).to_le_bytes());
    out.extend_from_slice(&HEADER_SIZE.to_le_bytes());
    // a type or name that is a number is written as 0xFFFF and the number
    for number in [kind, id] {
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&number.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes()); // data version
    let (flags, language) = if data_len == 0 { (0, 0) } else { (MEMORY_FLAGS, LANGUAGE_EN_US) };
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&language.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // version
    out.extend_from_slice(&0u32.to_le_bytes()); // characteristics
}

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    resource_header(out, kind, id, data.len());
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}
