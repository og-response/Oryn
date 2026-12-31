#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![deny(clippy::print_stderr)]

mod archives;
mod pictures;
mod properties;
mod read;
mod start;
mod tags;
mod update;
mod utilities;

#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: oryn_ui::host::PageAlloc = oryn_ui::host::PageAlloc;

fn main() {
    start::run()
}

/// The portable Windows .exe must tell the loader to take its own imported
/// DLLs from System32, closing the DLL-search-order planting hole. The flag is
/// set by `/DEPENDENTLOADFLAG:0x800` in build.rs and lands in the PE itself, so
/// this reads the test binary (built with the same flag) and checks the field.
#[cfg(all(test, windows, target_env = "msvc"))]
mod dll_search_hardening {
    fn rd16(b: &[u8], o: usize) -> Option<u16> {
        Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
    }

    fn rd32(b: &[u8], o: usize) -> Option<u32> {
        Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
    }

    /// The `DependentLoadFlags` of a PE's load config, or `None` when it has no
    /// load config directory at all.
    fn dependent_load_flags(pe: &[u8]) -> Option<u16> {
        let pe_off = rd32(pe, 0x3c)? as usize;
        if pe.get(pe_off..pe_off + 4)? != b"PE\0\0" {
            return None;
        }
        let sections = rd16(pe, pe_off + 6)? as usize;
        let opt = pe_off + 24;
        let opt_size = rd16(pe, pe_off + 20)? as usize;
        // The data directories follow the optional header: PE32+ has 112 bytes
        // before them, PE32 has 96. The load config is directory 10.
        let dirs = opt + if rd16(pe, opt)? == 0x20b { 112 } else { 96 };
        let lc_rva = rd32(pe, dirs + 10 * 8)?;
        if lc_rva == 0 {
            return None;
        }
        let table = opt + opt_size;
        for i in 0..sections {
            let s = table + 40 * i;
            let va = rd32(pe, s + 12)?;
            let span = rd32(pe, s + 8)?.max(rd32(pe, s + 16)?);
            if (va..va + span).contains(&lc_rva) {
                let raw = rd32(pe, s + 20)?;
                return rd16(pe, (lc_rva - va + raw) as usize + 0x4e);
            }
        }
        None
    }

    #[test]
    fn the_program_loads_its_own_dlls_from_system32() {
        const LOAD_LIBRARY_SEARCH_SYSTEM32: u16 = 0x0800;
        let exe = std::env::current_exe().expect("this test's own path");
        let bytes = std::fs::read(&exe).expect("read the test binary");
        let flags = dependent_load_flags(&bytes)
            .expect("the binary has a load config with DependentLoadFlags");
        assert_eq!(
            flags & LOAD_LIBRARY_SEARCH_SYSTEM32,
            LOAD_LIBRARY_SEARCH_SYSTEM32,
            "DependentLoadFlags is {flags:#06x}; the /DEPENDENTLOADFLAG flag is missing",
        );
    }
}
