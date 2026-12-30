#![no_std]
#![no_main]

extern crate alloc;

mod boot;
mod kernel;
mod serial;
mod memory;
mod display;
mod cpu;
mod platform;
mod desktop;
mod pointer;
mod ui;
mod compositor;
mod services;
mod disk;
mod transfer_fat;
mod usb_inventory;
mod hardware;
mod hi5fs;
mod hi5archive;
mod update_format;
mod update_sha;
mod compat_hash;
mod update;
mod power;
mod compat;
mod compat_objects;
mod compat_gdi;
mod compat_dc;
mod compat_path;
mod compat_unwind;
mod imports;
mod relocate;
mod trial;
mod pe32;
mod pe32_plan;
mod pe32_pages;
mod pe64_pages;
mod win_version;
mod pe32_sparse;
mod pe32_startup;
mod pe32_critical;
mod pe32_srw;
mod pe32_fls;
mod pe32_heap;
mod pe32_modules;
mod x86_trial;
mod x86_io;
mod pe32_sync;
mod persistfs;
mod trialfs;
mod winwindow;
mod winmenu;
mod wincontrols;
mod winpanel;
mod msi;
mod msi_file;
mod msi_install;
mod msi_actions;
mod msi_native;
mod procman;
mod runtime;
mod native_elf;
mod pegraph;
mod wingraph;
mod wincompat;
mod live_registry;
mod net;
mod cookies;
mod rmm_protocol;
mod rmm_agent;
mod http;
mod webpolicy;
mod webmedia;
mod web_components;
mod webpage;
mod webfont;
mod web_text;
mod hi5webcore;
mod browser_engine;
mod webjs;
mod hi5script;
mod heap;
mod security;
mod account;
mod sheet;
mod office;
mod office_pages;

use core::panic::PanicInfo;

// Firmware enters here; boot::start never returns. The kernel entry is separate
// logically, but linked into the same PE image for this first milestone.
#[no_mangle]
pub extern "efiapi" fn efi_main(image: usize, table: *mut boot::SystemTable) -> usize {
    serial::init();
    serial::line(concat!("H5K: BOOT v", env!("CARGO_PKG_VERSION")));
    // SAFETY: the firmware supplies the image handle and system table.
    unsafe { boot::start(image, table) }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    serial::line("H5K: PANIC");
    kernel::halt()
}
