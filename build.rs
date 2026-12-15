use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=icon.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let is_release = env::var("PROFILE").as_deref() == Ok("release");
    if is_release {
        let mut res = winres::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("ProductName", "FerroMonitor");
        res.set("FileDescription", "FerroMonitor");
        res.set("OriginalFilename", "ferromonitor.exe");
        res.set("InternalName", "FerroMonitor");
        if res.compile().is_ok() {
            return;
        }
    }

    // Fallback when windres.exe / rc.exe is not installed: emit x86_64 COFF .rsrc directly
    let ico = fs::read("icon.ico").expect("missing icon.ico");
    let rsrc_obj = build_coff_rsrc(&ico);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let obj_path = out_dir.join("ferromonitor_rsrc.o");
    fs::write(&obj_path, rsrc_obj).expect("failed to write COFF resource object");
    println!("cargo:rustc-link-arg={}", obj_path.display());
}

fn u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn align4(out: &mut Vec<u8>) {
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn push_wstr(out: &mut Vec<u8>, s: &str) {
    for u in s.encode_utf16() {
        push_u16(out, u);
    }
    push_u16(out, 0);
}

fn build_version_node<F>(key: &str, val_type: u16, val_len: u16, write_body: F) -> Vec<u8>
where
    F: FnOnce(&mut Vec<u8>),
{
    let mut buf = Vec::new();
    push_u16(&mut buf, 0); // wLength placeholder
    push_u16(&mut buf, val_len);
    push_u16(&mut buf, val_type);
    push_wstr(&mut buf, key);
    align4(&mut buf);
    write_body(&mut buf);
    let len = buf.len() as u16;
    buf[0..2].copy_from_slice(&len.to_le_bytes());
    buf
}

fn build_string_entry(key: &str, val: &str) -> Vec<u8> {
    let char_count = (val.encode_utf16().count() + 1) as u16;
    build_version_node(key, 1, char_count, |buf| {
        push_wstr(buf, val);
    })
}

fn build_version_info() -> Vec<u8> {
    let entries = [
        build_string_entry("FileDescription", "FerroMonitor"),
        build_string_entry("FileVersion", "0.2.0.0"),
        build_string_entry("InternalName", "FerroMonitor"),
        build_string_entry("OriginalFilename", "ferromonitor.exe"),
        build_string_entry("ProductName", "FerroMonitor"),
        build_string_entry("ProductVersion", "0.2.0.0"),
    ];

    let string_table = build_version_node("040904b0", 1, 0, |buf| {
        for e in &entries {
            align4(buf);
            buf.extend_from_slice(e);
        }
    });

    let string_file_info = build_version_node("StringFileInfo", 1, 0, |buf| {
        align4(buf);
        buf.extend_from_slice(&string_table);
    });

    let var_translation = build_version_node("Translation", 0, 4, |buf| {
        push_u16(buf, 0x0409); // US English
        push_u16(buf, 0x04B0); // Unicode UTF-16LE
    });

    let var_file_info = build_version_node("VarFileInfo", 1, 0, |buf| {
        align4(buf);
        buf.extend_from_slice(&var_translation);
    });

    // VS_VERSION_INFO root (Value = 52-byte VS_FIXEDFILEINFO)
    build_version_node("VS_VERSION_INFO", 0, 52, |buf| {
        push_u32(buf, 0xFEEF_04BD); // dwSignature
        push_u32(buf, 0x0001_0000); // dwStrucVersion
        push_u32(buf, 0x0000_0002); // dwFileVersionMS (0.2)
        push_u32(buf, 0x0000_0000); // dwFileVersionLS (0.0)
        push_u32(buf, 0x0000_0002); // dwProductVersionMS (0.2)
        push_u32(buf, 0x0000_0000); // dwProductVersionLS (0.0)
        push_u32(buf, 0x0000_003F); // dwFileFlagsMask
        push_u32(buf, 0x0000_0000); // dwFileFlags
        push_u32(buf, 0x0004_0004); // VOS_NT_WINDOWS32
        push_u32(buf, 0x0000_0001); // VFT_APP
        push_u32(buf, 0x0000_0000); // dwFileSubtype
        push_u32(buf, 0x0000_0000); // dwFileDateMS
        push_u32(buf, 0x0000_0000); // dwFileDateLS
        align4(buf);
        buf.extend_from_slice(&string_file_info);
        align4(buf);
        buf.extend_from_slice(&var_file_info);
    })
}

fn push_dir_header(out: &mut Vec<u8>, num_id_entries: u16) {
    push_u32(out, 0);
    push_u32(out, 0);
    push_u16(out, 0);
    push_u16(out, 0);
    push_u16(out, 0);
    push_u16(out, num_id_entries);
}

/// Emits a valid Windows x86_64 COFF `.rsrc` object with:
/// - RT_ICON (3) entries 1..=N
/// - RT_GROUP_ICON (14) entry 1
/// - RT_VERSION (16) entry 1 (ProductName & FileDescription = "FerroMonitor")
fn build_coff_rsrc(ico: &[u8]) -> Vec<u8> {
    assert!(ico.len() >= 6 && u16_le(ico, 2) == 1, "invalid .ico");
    let count = u16_le(ico, 4) as usize;
    assert!(count >= 1 && ico.len() >= 6 + count * 16);

    let mut images: Vec<&[u8]> = Vec::with_capacity(count);
    let mut grp_icon: Vec<u8> = Vec::with_capacity(6 + count * 14);
    grp_icon.extend_from_slice(&ico[0..6]);

    for i in 0..count {
        let entry_off = 6 + i * 16;
        let bytes_in_res = u32_le(ico, entry_off + 8) as usize;
        let img_off = u32_le(ico, entry_off + 12) as usize;
        images.push(&ico[img_off..img_off + bytes_in_res]);

        grp_icon.extend_from_slice(&ico[entry_off..entry_off + 12]);
        push_u16(&mut grp_icon, (i + 1) as u16);
    }

    let version_info = build_version_info();

    let mut rsrc: Vec<u8> = Vec::new();

    // Directory layout offsets:
    // Root dir: 16 + 3 * 8 = 40 bytes (Types: 3 = RT_ICON, 14 = RT_GROUP_ICON, 16 = RT_VERSION)
    let type_icon_dir_off = 40usize;
    let type_icon_dir_sz = 16 + count * 8;
    let type_grp_dir_off = type_icon_dir_off + type_icon_dir_sz;
    let type_grp_dir_sz = 16 + 8;
    let type_ver_dir_off = type_grp_dir_off + type_grp_dir_sz;
    let type_ver_dir_sz = 16 + 8;

    let lang_dirs_off = type_ver_dir_off + type_ver_dir_sz;
    let lang_dir_sz = 16 + 8;
    let grp_lang_dir_off = lang_dirs_off + count * lang_dir_sz;
    let ver_lang_dir_off = grp_lang_dir_off + lang_dir_sz;

    let data_entries_off = ver_lang_dir_off + lang_dir_sz;
    let total_items = count + 2; // count icons + 1 group icon + 1 version
    let mut payload_off = (data_entries_off + total_items * 16 + 3) & !3;

    // 1. Root directory (Types sorted: 3, 14, 16)
    push_dir_header(&mut rsrc, 3);
    push_u32(&mut rsrc, 3); // RT_ICON
    push_u32(&mut rsrc, 0x8000_0000 | type_icon_dir_off as u32);
    push_u32(&mut rsrc, 14); // RT_GROUP_ICON
    push_u32(&mut rsrc, 0x8000_0000 | type_grp_dir_off as u32);
    push_u32(&mut rsrc, 16); // RT_VERSION
    push_u32(&mut rsrc, 0x8000_0000 | type_ver_dir_off as u32);

    // 2. RT_ICON ID directory (1..=count)
    push_dir_header(&mut rsrc, count as u16);
    for i in 0..count {
        push_u32(&mut rsrc, (i + 1) as u32);
        push_u32(&mut rsrc, 0x8000_0000 | (lang_dirs_off + i * lang_dir_sz) as u32);
    }

    // 3. RT_GROUP_ICON ID directory (1)
    push_dir_header(&mut rsrc, 1);
    push_u32(&mut rsrc, 1);
    push_u32(&mut rsrc, 0x8000_0000 | grp_lang_dir_off as u32);

    // 4. RT_VERSION ID directory (1)
    push_dir_header(&mut rsrc, 1);
    push_u32(&mut rsrc, 1);
    push_u32(&mut rsrc, 0x8000_0000 | ver_lang_dir_off as u32);

    // 5. Language directories (0x0409)
    for i in 0..count {
        push_dir_header(&mut rsrc, 1);
        push_u32(&mut rsrc, 0x0409);
        push_u32(&mut rsrc, (data_entries_off + i * 16) as u32);
    }
    push_dir_header(&mut rsrc, 1);
    push_u32(&mut rsrc, 0x0409);
    push_u32(&mut rsrc, (data_entries_off + count * 16) as u32);
    push_dir_header(&mut rsrc, 1);
    push_u32(&mut rsrc, 0x0409);
    push_u32(&mut rsrc, (data_entries_off + (count + 1) * 16) as u32);

    // 6. IMAGE_RESOURCE_DATA_ENTRY records
    let mut relocs: Vec<u32> = Vec::with_capacity(total_items);
    let mut payloads: Vec<(usize, &[u8])> = Vec::with_capacity(total_items);

    for img in &images {
        relocs.push(rsrc.len() as u32);
        push_u32(&mut rsrc, payload_off as u32);
        push_u32(&mut rsrc, img.len() as u32);
        push_u32(&mut rsrc, 0);
        push_u32(&mut rsrc, 0);
        payloads.push((payload_off, img));
        payload_off = (payload_off + img.len() + 3) & !3;
    }

    relocs.push(rsrc.len() as u32);
    push_u32(&mut rsrc, payload_off as u32);
    push_u32(&mut rsrc, grp_icon.len() as u32);
    push_u32(&mut rsrc, 0);
    push_u32(&mut rsrc, 0);
    payloads.push((payload_off, &grp_icon));
    payload_off = (payload_off + grp_icon.len() + 3) & !3;

    relocs.push(rsrc.len() as u32);
    push_u32(&mut rsrc, payload_off as u32);
    push_u32(&mut rsrc, version_info.len() as u32);
    push_u32(&mut rsrc, 0);
    push_u32(&mut rsrc, 0);
    payloads.push((payload_off, &version_info));
    payload_off = (payload_off + version_info.len() + 3) & !3;

    // 7. Payloads
    for (off, bytes) in payloads {
        while rsrc.len() < off {
            rsrc.push(0);
        }
        rsrc.extend_from_slice(bytes);
    }
    while rsrc.len() < payload_off {
        rsrc.push(0);
    }

    // 8. COFF x86_64 object wrapper
    let ptr_to_raw = 20u32 + 40u32;
    let ptr_to_relocs = ptr_to_raw + rsrc.len() as u32;
    let ptr_to_symtab = ptr_to_relocs + (relocs.len() as u32) * 10;

    let mut obj: Vec<u8> = Vec::with_capacity(ptr_to_symtab as usize + 22);
    push_u16(&mut obj, 0x8664);
    push_u16(&mut obj, 1);
    push_u32(&mut obj, 0);
    push_u32(&mut obj, ptr_to_symtab);
    push_u32(&mut obj, 1);
    push_u16(&mut obj, 0);
    push_u16(&mut obj, 0);

    obj.extend_from_slice(b".rsrc\0\0\0");
    push_u32(&mut obj, 0);
    push_u32(&mut obj, 0);
    push_u32(&mut obj, rsrc.len() as u32);
    push_u32(&mut obj, ptr_to_raw);
    push_u32(&mut obj, ptr_to_relocs);
    push_u32(&mut obj, 0);
    push_u16(&mut obj, relocs.len() as u16);
    push_u16(&mut obj, 0);
    push_u32(&mut obj, 0x4000_0040);

    obj.extend_from_slice(&rsrc);

    for va in relocs {
        push_u32(&mut obj, va);
        push_u32(&mut obj, 0);
        push_u16(&mut obj, 0x0003);
    }

    obj.extend_from_slice(b".rsrc\0\0\0");
    push_u32(&mut obj, 0);
    push_u16(&mut obj, 1);
    push_u16(&mut obj, 0);
    obj.push(3);
    obj.push(0);
    push_u32(&mut obj, 4);

    obj
}
