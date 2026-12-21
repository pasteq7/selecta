//! The calls to Windows' portable device interface (MTP), kept to what a sync needs. Everything
//! here blocks for as long as the phone likes; [`super::phone`] adds the time limits.
use super::{compare::key, Entry};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    mem::ManuallyDrop,
    path::Path,
};
use windows::{
    core::{w, Interface, Result, GUID, HSTRING, PWSTR},
    Win32::{
        Devices::PortableDevices::*,
        Foundation::{E_FAIL, PROPERTYKEY},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree, CoUninitialize,
                IStream, StructuredStorage::*, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
                STGC_DEFAULT,
            },
            Variant::{VT_ERROR, VT_LPWSTR},
        },
    },
};

/// The object that holds a device's storages.
const DEVICE: &str = "DEVICE";
/// Ids read per call when listing a folder.
const BATCH: usize = 128;

/// COM for the current thread, for as long as this lives.
pub struct Com;
impl Com {
    pub fn start() -> Result<Self> {
        // SAFETY: paired with CoUninitialize in Drop; its users keep it on one thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: CoInitializeEx succeeded on this thread.
        unsafe { CoUninitialize() }
    }
}

/// Takes ownership of a string a COM call allocated.
fn take(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: a null-terminated string from the COM allocator, freed once.
    unsafe {
        let s = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        s
    }
}
fn create<T: Interface>(class: &GUID) -> Result<T> {
    // SAFETY: an in-process class; the caller names the interface it implements.
    unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Windows' path to the device, which depends on the USB port for some phones.
    pub path: String,
    pub name: String,
}
/// The portable devices connected now. Includes USB drives, which [`Device::is_phone`] tells apart.
pub fn connected() -> Result<Vec<Found>> {
    let manager: IPortableDeviceManager = create(&PortableDeviceManager)?;
    // SAFETY: each buffer is as long as the count passed with it.
    unsafe {
        manager.RefreshDeviceList()?;
        let mut count = 0;
        manager.GetDevices(std::ptr::null_mut(), &raw mut count)?;
        if count == 0 {
            return Ok(Vec::new());
        }
        let mut ids = vec![PWSTR::null(); count as usize];
        manager.GetDevices(ids.as_mut_ptr(), &raw mut count)?;
        Ok(ids
            .into_iter()
            .take(count as usize)
            .map(|id| {
                let path = take(id);
                let mut text = [0u16; 256];
                let mut len = text.len() as u32;
                let name = PWSTR(text.as_mut_ptr());
                let named = manager
                    .GetDeviceFriendlyName(&HSTRING::from(&path), name, &raw mut len)
                    .is_ok();
                let end = text.iter().position(|c| *c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(&text[..end]);
                Found {
                    name: if named { name } else { String::new() },
                    path,
                }
            })
            .collect())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Storage {
    object: String,
    /// Stays the same between connections.
    pub id: String,
    pub name: String,
    pub free: u64,
    pub capacity: u64,
}

pub struct Device {
    content: IPortableDeviceContent,
    properties: IPortableDeviceProperties,
    // Closes the connection when dropped, so it goes last.
    _device: IPortableDevice,
}
impl Device {
    pub fn open(path: &str) -> Result<Self> {
        let client = values()?;
        let device: IPortableDevice = create(&PortableDeviceFTM)?;
        // SAFETY: plain COM calls with interfaces and strings that outlive them.
        unsafe {
            client.SetStringValue(&WPD_CLIENT_NAME, w!("Selecta"))?;
            client.SetUnsignedIntegerValue(&WPD_CLIENT_MAJOR_VERSION, 1)?;
            client.SetUnsignedIntegerValue(&WPD_CLIENT_MINOR_VERSION, 0)?;
            client.SetUnsignedIntegerValue(&WPD_CLIENT_REVISION, 0)?;
            device.Open(&HSTRING::from(path), &client)?;
            let content = device.Content()?;
            Ok(Self {
                properties: content.Properties()?,
                content,
                _device: device,
            })
        }
    }

    fn values(&self, object: &str, keys: &[&PROPERTYKEY]) -> Result<IPortableDeviceValues> {
        let wanted: IPortableDeviceKeyCollection = create(&PortableDeviceKeyCollection)?;
        // SAFETY: plain COM calls with interfaces and strings that outlive them.
        unsafe {
            for key in keys {
                wanted.Add(*key)?;
            }
            self.properties.GetValues(&HSTRING::from(object), &wanted)
        }
    }

    /// True for phones and players, which speak MTP; USB drives do not.
    pub fn is_phone(&self) -> Result<bool> {
        let values = self.values(DEVICE, &[&WPD_DEVICE_PROTOCOL])?;
        Ok(text(&values, &WPD_DEVICE_PROTOCOL).starts_with("MTP"))
    }

    /// The same for one phone on every port; empty when it does not say.
    pub fn serial(&self) -> Result<String> {
        let values = self.values(DEVICE, &[&WPD_DEVICE_SERIAL_NUMBER])?;
        Ok(text(&values, &WPD_DEVICE_SERIAL_NUMBER))
    }

    /// Empty while the phone is locked or only charges.
    pub fn storages(&self) -> Result<Vec<Storage>> {
        let mut storages = Vec::new();
        for object in self.children(DEVICE)? {
            let values = self.values(
                &object,
                &[
                    &WPD_FUNCTIONAL_OBJECT_CATEGORY,
                    &WPD_OBJECT_NAME,
                    &WPD_OBJECT_PERSISTENT_UNIQUE_ID,
                    &WPD_STORAGE_FREE_SPACE_IN_BYTES,
                    &WPD_STORAGE_CAPACITY,
                ],
            )?;
            // SAFETY: reads a property by key.
            let category = unsafe { values.GetGuidValue(&WPD_FUNCTIONAL_OBJECT_CATEGORY) };
            if category != Ok(WPD_FUNCTIONAL_CATEGORY_STORAGE) {
                continue;
            }
            storages.push(Storage {
                id: text(&values, &WPD_OBJECT_PERSISTENT_UNIQUE_ID),
                name: text(&values, &WPD_OBJECT_NAME),
                free: number(&values, &WPD_STORAGE_FREE_SPACE_IN_BYTES),
                capacity: number(&values, &WPD_STORAGE_CAPACITY),
                object,
            });
        }
        Ok(storages)
    }

    fn children(&self, object: &str) -> Result<Vec<String>> {
        let mut out = Vec::new();
        // SAFETY: `fetched` ids are written to `ids`, each then owned by `take`.
        unsafe {
            let list = self.content.EnumObjects(0, &HSTRING::from(object), None)?;
            loop {
                let mut ids = [PWSTR::null(); BATCH];
                let mut fetched = 0;
                list.Next(&mut ids, &raw mut fetched).ok()?;
                if fetched == 0 {
                    return Ok(out);
                }
                out.extend(ids.into_iter().take(fetched as usize).map(take));
            }
        }
    }

    pub fn files(&self, storage: &Storage) -> Files<'_> {
        Files {
            device: self,
            storage: storage.object.clone(),
            ids: HashMap::new(),
            read: HashSet::new(),
        }
    }

    fn item(&self, object: &str) -> Result<Item> {
        let values = self.values(
            object,
            &[
                &WPD_OBJECT_ORIGINAL_FILE_NAME,
                &WPD_OBJECT_NAME,
                &WPD_OBJECT_SIZE,
                &WPD_OBJECT_CONTENT_TYPE,
            ],
        )?;
        let name = text(&values, &WPD_OBJECT_ORIGINAL_FILE_NAME);
        // SAFETY: reads a property by key.
        let kind = unsafe { values.GetGuidValue(&WPD_OBJECT_CONTENT_TYPE) };
        Ok(Item {
            name: if name.is_empty() {
                text(&values, &WPD_OBJECT_NAME)
            } else {
                name
            },
            size: number(&values, &WPD_OBJECT_SIZE),
            folder: kind == Ok(WPD_CONTENT_TYPE_FOLDER),
        })
    }

    fn make_folder(&self, parent: &str, name: &str) -> Result<String> {
        let object = new_object(parent, name, &WPD_CONTENT_TYPE_FOLDER)?;
        let mut id = PWSTR::null();
        // SAFETY: the new object's id is written to `id` and owned by `take`.
        unsafe {
            object.SetGuidValue(&WPD_OBJECT_FORMAT, &WPD_OBJECT_FORMAT_PROPERTIES_ONLY)?;
            self.content
                .CreateObjectWithPropertiesOnly(&object, &raw mut id)?;
        }
        Ok(take(id))
    }

    fn write(&self, parent: &str, name: &str, from: &Path) -> Result<String> {
        let mut file = std::fs::File::open(from)?;
        let size = file.metadata()?.len();
        let object = new_object(parent, name, &WPD_CONTENT_TYPE_GENERIC_FILE)?;
        let (mut stream, mut block) = (None::<IStream>, 0);
        // SAFETY: every write passes a buffer with its length.
        unsafe {
            object.SetGuidValue(&WPD_OBJECT_FORMAT, &WPD_OBJECT_FORMAT_UNSPECIFIED)?;
            object.SetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE, size)?;
            self.content.CreateObjectWithPropertiesAndData(
                &object,
                &raw mut stream,
                &raw mut block,
                std::ptr::null_mut(),
            )?;
            let stream = stream.ok_or(E_FAIL)?;
            let mut buffer = vec![0u8; (block as usize).clamp(64 * 1024, 4 * 1024 * 1024)];
            loop {
                let read = file.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                let mut rest = &buffer[..read];
                while !rest.is_empty() {
                    let mut written = 0;
                    stream
                        .Write(
                            rest.as_ptr().cast(),
                            rest.len() as u32,
                            Some(&raw mut written),
                        )
                        .ok()?;
                    if written == 0 {
                        return Err(E_FAIL.into());
                    }
                    rest = &rest[(written as usize).min(rest.len())..];
                }
            }
            stream.Commit(STGC_DEFAULT)?;
            Ok(take(
                stream.cast::<IPortableDeviceDataStream>()?.GetObjectID()?,
            ))
        }
    }

    /// Deletes objects that have nothing in them.
    fn delete(&self, objects: &[String]) -> Result<()> {
        let list: IPortableDevicePropVariantCollection =
            create(&PortableDevicePropVariantCollection)?;
        let mut results = None;
        // SAFETY: the collection copies each value; the results are read by index.
        unsafe {
            for object in objects {
                list.Add(&raw const *id_value(object))?;
            }
            self.content.Delete(
                PORTABLE_DEVICE_DELETE_NO_RECURSION.0 as u32,
                &list,
                &raw mut results,
            )?;
            // Some objects may have stayed even when the call itself worked.
            let Some(results) = results else {
                return Ok(());
            };
            let mut count = 0;
            results.GetCount(&raw mut count)?;
            for index in 0..count {
                let mut value = PROPVARIANT::default();
                results.GetAt(index, &raw mut value)?;
                if value.vt() == VT_ERROR {
                    windows::core::HRESULT(value.Anonymous.Anonymous.Anonymous.scode).ok()?;
                }
            }
        }
        Ok(())
    }
}

struct Item {
    name: String,
    size: u64,
    folder: bool,
}

/// The files on one storage, with the ids of everything seen so far.
pub struct Files<'a> {
    device: &'a Device,
    storage: String,
    /// Object ids of files and folders by [`key`] of their path.
    ids: HashMap<String, String>,
    /// The folders whose contents are all in `ids`, by the same key; '' is the storage.
    read: HashSet<String>,
}
impl Files<'_> {
    /// The id of a file or folder, reading the folders on the way to it when needed.
    fn find(&mut self, path: &str) -> Result<Option<String>> {
        let (mut at, mut object) = (String::new(), self.storage.clone());
        for name in path.split('/').filter(|n| !n.is_empty()) {
            let next = join(&at, &key(name));
            if !self.ids.contains_key(&next) && !self.read.contains(&at) {
                self.read(&at, &object)?;
            }
            let Some(id) = self.ids.get(&next) else {
                return Ok(None);
            };
            object.clone_from(id);
            at = next;
        }
        Ok(Some(object))
    }
    /// Reads what is in one folder.
    fn read(&mut self, at: &str, object: &str) -> Result<Vec<(Item, String)>> {
        let mut items = Vec::new();
        for id in self.device.children(object)? {
            let item = self.device.item(&id)?;
            self.ids.insert(join(at, &key(&item.name)), id.clone());
            items.push((item, id));
        }
        self.read.insert(at.to_owned());
        Ok(items)
    }

    /// Every file in these folders and below, read again. The folders on the way to them are read
    /// once per connection.
    pub fn list(&mut self, folders: &[String]) -> Result<Vec<Entry>> {
        let mut files = Vec::new();
        for folder in folders {
            let Some(object) = self.find(folder)? else {
                continue;
            };
            let mut open = vec![(folder.clone(), object)];
            while let Some((path, object)) = open.pop() {
                for (item, id) in self.read(&key(&path), &object)? {
                    let path = join(&path, &item.name);
                    if item.folder {
                        open.push((path, id));
                    } else {
                        files.push(Entry {
                            path,
                            size: item.size,
                        });
                    }
                }
            }
        }
        Ok(files)
    }

    /// The names of the folders in a folder, or None when it does not exist.
    pub fn folders(&mut self, folder: &str) -> Result<Option<Vec<String>>> {
        let Some(object) = self.find(folder)? else {
            return Ok(None);
        };
        let items = self.read(&key(folder), &object)?;
        let folders = items.into_iter().filter(|(item, _)| item.folder);
        Ok(Some(folders.map(|(item, _)| item.name).collect()))
    }

    pub fn free(&self) -> Result<u64> {
        let values = self
            .device
            .values(&self.storage, &[&WPD_STORAGE_FREE_SPACE_IN_BYTES])?;
        Ok(number(&values, &WPD_STORAGE_FREE_SPACE_IN_BYTES))
    }

    pub fn put(&mut self, path: &str, from: &Path) -> Result<u64> {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let (mut at, mut parent) = (String::new(), self.storage.clone());
        for part in folder.split('/').filter(|p| !p.is_empty()) {
            at = join(&at, part);
            parent = match self.find(&at)? {
                Some(id) => id,
                None => {
                    let id = self.device.make_folder(&parent, part)?;
                    self.ids.insert(key(&at), id.clone());
                    self.read.insert(key(&at));
                    id
                }
            };
        }
        let id = self.device.write(&parent, name, from)?;
        let size = self.device.item(&id)?.size;
        self.ids.insert(key(path), id);
        Ok(size)
    }

    /// What a file on the device really holds.
    #[cfg(test)]
    pub fn bytes(&mut self, path: &str) -> Result<Vec<u8>> {
        let id = self.find(path)?.ok_or(E_FAIL)?;
        let (mut stream, mut block) = (None::<IStream>, 0);
        let mut out = Vec::new();
        // SAFETY: every read passes a buffer with its length.
        unsafe {
            self.device.content.Transfer()?.GetStream(
                &HSTRING::from(&id),
                &WPD_RESOURCE_DEFAULT,
                0,
                &raw mut block,
                &raw mut stream,
            )?;
            let stream = stream.ok_or(E_FAIL)?;
            let mut buffer = vec![0u8; 256 * 1024];
            loop {
                let mut read = 0;
                stream
                    .Read(
                        buffer.as_mut_ptr().cast(),
                        buffer.len() as u32,
                        Some(&raw mut read),
                    )
                    .ok()?;
                if read == 0 {
                    return Ok(out);
                }
                out.extend_from_slice(&buffer[..read as usize]);
            }
        }
    }

    pub fn remove(&mut self, paths: &[String]) -> Result<()> {
        let mut objects = Vec::new();
        for path in paths {
            objects.extend(self.find(path)?);
        }
        if !objects.is_empty() {
            self.device.delete(&objects)?;
        }
        for path in paths {
            self.ids.remove(&key(path));
        }
        for path in paths {
            self.prune(&key(path));
        }
        Ok(())
    }

    /// Deletes the folders Selecta made that held `path` and hold nothing now, and then the
    /// default folder, which only Selecta uses. A folder someone chose stays, even empty. One
    /// that cannot be deleted is no reason to stop a sync; the phone refuses when something was
    /// put in it meanwhile.
    fn prune(&mut self, path: &str) {
        let depth = |path: &str| path.split('/').count();
        // Songs are at `artist/album/song` in the chosen folder, playlists in `Playlists`.
        let below = if path.ends_with(super::lists::EXTENSION) {
            2
        } else {
            3
        };
        let chosen = depth(path).saturating_sub(below).max(1);
        let mut folder = path;
        while let Some((parent, _)) = folder.rsplit_once('/') {
            folder = parent;
            if depth(folder) <= chosen && folder != key(super::FOLDER) {
                return;
            }
            let Some(id) = self.ids.get(folder).cloned() else {
                continue; // Deleted with another file of the album.
            };
            let inside = format!("{folder}/");
            let empty = !self.ids.keys().any(|k| k.starts_with(&inside));
            if !empty || !self.read.contains(folder) || self.device.delete(&[id]).is_err() {
                return;
            }
            self.ids.remove(folder);
            self.read.remove(folder);
        }
    }
}
fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.into()
    } else {
        format!("{folder}/{name}")
    }
}

fn values() -> Result<IPortableDeviceValues> {
    create(&PortableDeviceValues)
}
fn text(values: &IPortableDeviceValues, key: &PROPERTYKEY) -> String {
    // SAFETY: reads a property by key; the string is owned by `take`.
    unsafe { values.GetStringValue(key) }.map_or_else(|_| String::new(), take)
}
fn number(values: &IPortableDeviceValues, key: &PROPERTYKEY) -> u64 {
    // SAFETY: reads a property by key.
    unsafe { values.GetUnsignedLargeIntegerValue(key) }.unwrap_or(0)
}
fn new_object(parent: &str, name: &str, kind: &GUID) -> Result<IPortableDeviceValues> {
    let object = values()?;
    let name = HSTRING::from(name);
    // SAFETY: the values copy what they are given.
    unsafe {
        object.SetStringValue(&WPD_OBJECT_PARENT_ID, &HSTRING::from(parent))?;
        object.SetStringValue(&WPD_OBJECT_NAME, &name)?;
        object.SetStringValue(&WPD_OBJECT_ORIGINAL_FILE_NAME, &name)?;
        object.SetGuidValue(&WPD_OBJECT_CONTENT_TYPE, kind)?;
    }
    Ok(object)
}
/// An object id as the string type the device interface asks for. Boxed only to be passed on.
fn id_value(id: &str) -> Box<PROPVARIANT> {
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    // SAFETY: the copy comes from COM's allocator and is freed when the PROPVARIANT drops.
    let copy = unsafe {
        let copy = CoTaskMemAlloc(wide.len() * 2).cast::<u16>();
        assert!(!copy.is_null(), "out of memory");
        std::ptr::copy_nonoverlapping(wide.as_ptr(), copy, wide.len());
        copy
    };
    Box::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_LPWSTR,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    pwszVal: PWSTR(copy),
                },
            }),
        },
    })
}
