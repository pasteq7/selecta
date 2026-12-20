//! Says when a phone is plugged in or out, without checking in a loop.
use super::*;
use std::ffi::c_void;
use windows_sys::{
    core::GUID,
    Win32::Devices::DeviceAndDriverInstallation::{
        CM_Register_Notification, CM_Unregister_Notification,
        CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL, CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL,
        CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_0, CM_NOTIFY_FILTER_0_0,
        CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, HCMNOTIFICATION,
    },
};

/// The interface class of portable devices (GUID_DEVINTERFACE_WPD).
const PORTABLE: GUID = GUID::from_u128(0x6ac27878_a6fa_4155_ba85_f98f491d4f33);

type Tell = Box<dyn Fn() + Send + Sync>;

/// Watches for as long as it lives.
pub struct Watch {
    handle: HCMNOTIFICATION,
    tell: *mut Tell,
}
// SAFETY: the handle is only used to unregister, and `Tell` is Send and Sync.
unsafe impl Send for Watch {}
// SAFETY: as above; a shared Watch offers nothing to call.
unsafe impl Sync for Watch {}

impl Watch {
    /// Calls `tell` on a Windows thread whenever a portable device comes or goes. It must return
    /// quickly and not talk to the device itself.
    pub fn start(tell: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let tell: *mut Tell = Box::into_raw(Box::new(Box::new(tell)));
        let filter = CM_NOTIFY_FILTER {
            cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
            Flags: 0,
            FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            Reserved: 0,
            u: CM_NOTIFY_FILTER_0 {
                DeviceInterface: CM_NOTIFY_FILTER_0_0 {
                    ClassGuid: PORTABLE,
                },
            },
        };
        let mut handle = HCMNOTIFICATION::default();
        // SAFETY: `tell` outlives the registration: it is freed only after unregistering, which
        // waits for callbacks in progress.
        let code = unsafe {
            CM_Register_Notification(
                &raw const filter,
                tell.cast::<c_void>(),
                Some(changed),
                &raw mut handle,
            )
        };
        if code != 0 {
            // SAFETY: nothing was registered, so this is the only pointer to it.
            drop(unsafe { Box::from_raw(tell) });
            return Err(format!("Windows cannot say when a phone is plugged in ({code})").into());
        }
        Ok(Self { handle, tell })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: see `start`.
        unsafe {
            if CM_Unregister_Notification(self.handle) == 0 {
                drop(Box::from_raw(self.tell));
            }
        }
    }
}

unsafe extern "system" fn changed(
    _: HCMNOTIFICATION,
    tell: *const c_void,
    action: i32,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    if action == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL
        || action == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL
    {
        // SAFETY: the pointer given to CM_Register_Notification, valid until unregistered.
        let tell = unsafe { &*tell.cast::<Tell>() };
        // A panic must not cross into Windows.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(tell));
    }
    0
}
