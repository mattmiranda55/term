//! Puts the icon into the Windows program, where Explorer and the taskbar look for it.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icon/AppIcon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let file = Path::new(&std::env::var("OUT_DIR").unwrap()).join("icon.res");
    std::fs::write(&file, resources(&std::fs::read("icon/AppIcon.ico").unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bins={}", file.display());
}

/// Every picture in the .ico file becomes a resource of its own, and a group lists them.
fn resources(ico: &[u8]) -> Vec<u8> {
    const PICTURE: u16 = 3;
    const GROUP: u16 = 14;
    const ENTRY: usize = 16;
    let number = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    // A resource file starts with an empty resource.
    let mut file = resource(0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for index in 0..count {
        let entry = 6 + usize::from(index) * ENTRY;
        let (size, start) = (number(entry + 8), number(entry + 12));
        file.extend(resource(PICTURE, index + 1, &ico[start..start + size]));
        // The same entry, with the number of the picture in place of where it starts.
        group.extend(&ico[entry..entry + 12]);
        group.extend((index + 1).to_le_bytes());
    }
    file.extend(resource(GROUP, 1, &group));
    file
}

fn resource(kind: u16, id: u16, data: &[u8]) -> Vec<u8> {
    const HEADER: u32 = 32;
    let mut bytes = [data.len() as u32, HEADER].map(u32::to_le_bytes).concat();
    // 0xffff says that a number follows, and not a name. The rest is flags, a language and versions.
    bytes.extend([0xffff, kind, 0xffff, id].map(u16::to_le_bytes).concat());
    bytes.extend([0; 16]);
    bytes.extend(data);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}
