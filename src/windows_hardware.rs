//! Windows topology, memory, CPU identity and DXGI adapter detection.
use std::{ffi::c_void, mem::size_of, ptr};

use windows_sys::{
    Win32::System::{
        Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    },
    core::GUID,
};

use crate::hardware::Adapter;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetActiveProcessorCount(group: u16) -> u32;
    fn GetLogicalProcessorInformationEx(relationship: i32, buffer: *mut c_void, length: *mut u32) -> i32;
}

pub fn system() -> (Option<usize>, Option<usize>, Option<u64>, Option<u64>) {
    // SAFETY: 0xffff requests all active processor groups and takes no pointers.
    let logical = unsafe { GetActiveProcessorCount(0xffff) } as usize;
    // SAFETY: MEMORYSTATUSEX contains only scalar fields, then dwLength is set.
    let mut memory: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    memory.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: memory is writable and initialized with its documented length.
    let available = unsafe { GlobalMemoryStatusEx(&mut memory) } != 0;
    (physical_cores(), (logical > 0).then_some(logical),
        available.then_some(memory.ullTotalPhys), available.then_some(memory.ullAvailPhys))
}

fn physical_cores() -> Option<usize> {
    const RELATION_PROCESSOR_CORE: i32 = 0;
    let mut length = 0u32;
    // SAFETY: the initial null-buffer call requests only the required length.
    unsafe { GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, ptr::null_mut(), &mut length) };
    if length == 0 || length > 1024 * 1024 { return None; }
    let mut buffer = vec![0u64; (length as usize).div_ceil(size_of::<u64>())];
    let capacity = buffer.len() * size_of::<u64>();
    // SAFETY: this aligned buffer is live, writable and large enough for the input length.
    let status = unsafe { GetLogicalProcessorInformationEx(RELATION_PROCESSOR_CORE, buffer.as_mut_ptr().cast(), &mut length) };
    if status == 0 || length as usize > capacity { return None; }
    // SAFETY: the initialized backing allocation covers the returned length.
    let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), length as usize) };
    count_cores(bytes)
}

fn count_cores(mut bytes: &[u8]) -> Option<usize> {
    let mut count = 0;
    while !bytes.is_empty() {
        // SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX begins with Relationship and Size.
        let relationship = u32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?);
        let size = u32::from_ne_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
        if relationship != 0 || size < 8 { return None; }
        bytes = bytes.get(size..)?;
        count += 1;
    }
    (count > 0).then_some(count)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn cpu_field(field: &str) -> Option<String> {
    let key = wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0");
    let field = wide(field);
    let mut output = [0u16; 256];
    let mut size = size_of::<[u16; 256]>() as u32;
    // SAFETY: the two strings are NUL-terminated and output/size are writable.
    let result = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), field.as_ptr(), RRF_RT_REG_SZ,
            ptr::null_mut(), output.as_mut_ptr().cast(), &mut size)
    };
    (result == 0).then(|| display_utf16(&output)).flatten()
}

fn display_utf16(buf: &[u16]) -> Option<String> {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let value: String = String::from_utf16_lossy(&buf[..end]).chars().filter(|c| !c.is_control()).collect();
    let value = value.trim();
    (!value.is_empty()).then(|| value.into())
}

pub fn inventory() -> (Option<String>, Option<String>, Option<Vec<Adapter>>) {
    let vendor = cpu_field("VendorIdentifier").map(|value| match value.as_str() {
        "GenuineIntel" => "Intel".into(),
        "AuthenticAMD" => "AMD".into(),
        _ => value,
    });
    (vendor, cpu_field("ProcessorNameString"), adapters())
}

// Minimal COM projections for the Windows SDK interfaces used below.
const FACTORY1: GUID = GUID {
    data1: 0x770aae78, data2: 0xf26f, data3: 0x4dba,
    data4: [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87],
};
const D3D12_DEVICE: GUID = GUID {
    data1: 0x189819f1, data2: 0x1db6, data3: 0x4b57,
    data4: [0xbe, 0x54, 0x18, 0x21, 0x33, 0x9b, 0x85, 0xf7],
};
const DXGI_ERROR_NOT_FOUND: i32 = 0x887a0002_u32 as i32;
const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;
const FEATURE_LEVEL_11_0: u32 = 0xb000;
const D3D12_FEATURE_ARCHITECTURE: u32 = 1;

#[link(name = "dxgi")]
unsafe extern "system" {
    fn CreateDXGIFactory1(iid: *const GUID, factory: *mut *mut c_void) -> i32;
}

#[link(name = "d3d12")]
unsafe extern "system" {
    fn D3D12CreateDevice(adapter: *mut c_void, minimum_level: u32, iid: *const GUID, device: *mut *mut c_void) -> i32;
}

struct Com(*mut c_void);

impl Com {
    fn from_result(hr: i32, object: *mut c_void) -> Option<Self> {
        if hr >= 0 && !object.is_null() { Some(Self(object)) } else { None }
    }

    fn method(&self, slot: usize) -> *const c_void {
        // SAFETY: this wrapper owns a live COM interface; callers use slots
        // from the corresponding SDK interface (including inherited methods).
        unsafe { *(*self.0.cast::<*const *const c_void>()).add(slot) }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0.is_null() { return; }
        // SAFETY: IUnknown::Release is vtable slot 2 on all these interfaces.
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            unsafe { std::mem::transmute(self.method(2)) };
        unsafe { release(self.0) };
    }
}

#[repr(C)]
struct AdapterDesc1 {
    description: [u16; 128],
    vendor_id: u32,
    device_id: u32,
    subsystem_id: u32,
    revision: u32,
    dedicated_video: usize,
    dedicated_system: usize,
    shared_system: usize,
    luid_low: u32,
    luid_high: i32,
    flags: u32,
}

#[repr(C)]
#[derive(Default)]
struct Architecture {
    node_index: u32,
    tile_based: i32,
    uma: i32,
    cache_coherent_uma: i32,
}

pub(crate) fn adapters() -> Option<Vec<Adapter>> {
    let mut raw = ptr::null_mut();
    // SAFETY: the IID belongs to IDXGIFactory1 and raw is its writable out-pointer.
    let factory = Com::from_result(unsafe { CreateDXGIFactory1(&FACTORY1, &mut raw) }, raw)?;
    let enumerate: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
        unsafe { std::mem::transmute(factory.method(12)) }; // IDXGIFactory1::EnumAdapters1
    let mut found = Vec::new();
    for index in 0..32 {
        raw = ptr::null_mut();
        // SAFETY: factory is live; the method writes an owned IDXGIAdapter1 to raw on success.
        let hr = unsafe { enumerate(factory.0, index, &mut raw) };
        if hr == DXGI_ERROR_NOT_FOUND { return Some(found); }
        let adapter = Com::from_result(hr, raw)?;
        let get_desc: unsafe extern "system" fn(*mut c_void, *mut AdapterDesc1) -> i32 =
            unsafe { std::mem::transmute(adapter.method(10)) }; // IDXGIAdapter1::GetDesc1
        // SAFETY: AdapterDesc1 mirrors DXGI_ADAPTER_DESC1 and is zeroable.
        let mut desc: AdapterDesc1 = unsafe { std::mem::zeroed() };
        if unsafe { get_desc(adapter.0, &mut desc) } < 0 || desc.flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0 { continue; }
        let (direct3d12, unified_memory) = architecture(&adapter);
        found.push(Adapter {
            vendor_id: desc.vendor_id,
            model: display_utf16(&desc.description).unwrap_or_else(|| "unknown model".into()),
            dedicated: Some(desc.dedicated_video as u64),
            shared: Some(desc.shared_system as u64),
            unified_memory,
            direct3d12,
        });
    }
    Some(found)
}

fn architecture(adapter: &Com) -> (bool, Option<bool>) {
    let mut raw = ptr::null_mut();
    // SAFETY: adapter is a live IDXGIAdapter1 and the requested IID is ID3D12Device.
    let hr = unsafe { D3D12CreateDevice(adapter.0, FEATURE_LEVEL_11_0, &D3D12_DEVICE, &mut raw) };
    let Some(device) = Com::from_result(hr, raw) else { return (false, None); };
    let check: unsafe extern "system" fn(*mut c_void, u32, *mut c_void, u32) -> i32 =
        unsafe { std::mem::transmute(device.method(13)) }; // ID3D12Device::CheckFeatureSupport
    let mut data = Architecture::default();
    // SAFETY: node zero is selected and the feature matches the sized output struct.
    let hr = unsafe { check(device.0, D3D12_FEATURE_ARCHITECTURE, ptr::from_mut(&mut data).cast(), size_of::<Architecture>() as u32) };
    (true, (hr >= 0).then_some(data.uma != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topology_records_are_bounded() {
        let mut records = [0u8; 20];
        records[4..8].copy_from_slice(&12u32.to_ne_bytes());
        records[16..20].copy_from_slice(&8u32.to_ne_bytes());
        assert_eq!(count_cores(&records), Some(2));
        assert_eq!(count_cores(&records[..19]), None);
        assert_eq!(count_cores(&[0; 8]), None);
    }
}
