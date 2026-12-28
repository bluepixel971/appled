//! Reads the OS version of iPhones and iPads through the photo import driver
//! that is part of Windows, for when Apple's device service is not installed.

use windows::{
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                CM_Get_Device_IDW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
                CR_SUCCESS, MAX_DEVICE_ID_LEN,
            },
            PortableDevices::{
                IPortableDevice, IPortableDeviceManager, IPortableDeviceValues, PortableDeviceFTM,
                PortableDeviceManager, PortableDeviceValues, WPD_CLIENT_DESIRED_ACCESS,
                WPD_DEVICE_FIRMWARE_VERSION,
            },
        },
        Foundation::GENERIC_READ,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree,
        },
    },
    core::{HSTRING, PCWSTR, PWSTR, Result, w},
};

/// USB serial numbers and OS versions of the connected Apple devices. Devices
/// that do not answer, e.g. because they are locked, are left out.
pub fn os_versions() -> Vec<(String, String)> {
    let Ok(ids) = device_ids() else {
        return Vec::new();
    };
    ids.into_iter()
        .filter(|id| id.to_lowercase().contains("vid_05ac"))
        .filter_map(|id| Some((usb_serial(&id)?, os_version(&id).ok()?)))
        .collect()
}

fn device_ids() -> Result<Vec<String>> {
    // SAFETY: the first call only asks for the count, which sizes the buffer of
    // the second. Windows allocates the strings, which are copied and freed once.
    unsafe {
        // Fails if the thread is already initialized, which is just as good.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let manager: IPortableDeviceManager =
            CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER)?;
        manager.RefreshDeviceList()?;
        let mut count = 0;
        manager.GetDevices(std::ptr::null_mut(), &mut count)?;
        let mut ids = vec![PWSTR::null(); count as usize];
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        manager.GetDevices(ids.as_mut_ptr(), &mut count)?;
        Ok(ids
            .into_iter()
            .take(count as usize)
            .filter(|id| !id.is_null())
            .filter_map(|id| take_string(id))
            .collect())
    }
}

fn os_version(id: &str) -> Result<String> {
    // SAFETY: plain COM calls; every pointer passed outlives its call.
    unsafe {
        let access: IPortableDeviceValues =
            CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER)?;
        access.SetUnsignedIntegerValue(&WPD_CLIENT_DESIRED_ACCESS, GENERIC_READ.0)?;
        let device: IPortableDevice =
            CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER)?;
        device.Open(&HSTRING::from(id), &access)?;
        let values = device
            .Content()?
            .Properties()?
            .GetValues(w!("DEVICE"), None)?;
        let version = values.GetStringValue(&WPD_DEVICE_FIRMWARE_VERSION)?;
        Ok(take_string(version).unwrap_or_default())
    }
}

/// The driver sits on one interface of the USB device; the parent is the device
/// itself, whose ID ends in the serial number.
fn usb_serial(id: &str) -> Option<String> {
    // `\\?\usb#vid_05ac&pid_12a8&mi_00#7&2399e55&0&0000#{class}`
    let (instance, _class) = id.strip_prefix(r"\\?\")?.rsplit_once('#')?;
    let instance = HSTRING::from(instance.replace('#', r"\"));
    let mut buffer = [0; MAX_DEVICE_ID_LEN as usize + 1];
    // SAFETY: the pointers are valid for each call, and the buffer has the
    // documented maximum size.
    unsafe {
        let (mut node, mut parent) = (0, 0);
        let instance = PCWSTR(instance.as_ptr());
        if CM_Locate_DevNodeW(&mut node, instance, CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS
            || CM_Get_Parent(&mut parent, node, 0) != CR_SUCCESS
            || CM_Get_Device_IDW(parent, &mut buffer, 0) != CR_SUCCESS
        {
            return None;
        }
    }
    let length = buffer.iter().position(|&unit| unit == 0)?;
    let parent = String::from_utf16_lossy(&buffer[..length]);
    Some(parent.rsplit_once('\\')?.1.to_owned())
}

/// Copies and frees a string that Windows allocated.
///
/// # Safety
/// `text` must be a valid string from the COM allocator, not used afterwards.
unsafe fn take_string(text: PWSTR) -> Option<String> {
    // SAFETY: guaranteed by the caller.
    unsafe {
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}
