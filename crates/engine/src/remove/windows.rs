//! How Windows throws things away. Its shell is asked to, as Explorer does, and it says where in the Recycle Bin a thing
//! landed. Windows deletes for good what the bin can't take, like a file larger than the bin. It says so right before,
//! and then CleanCraft calls it off.
use super::{Barrier, FileId, RemoveError};
use crate::progress::Progress;
use crate::sys::wide;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IBindCtx,
};
use windows::Win32::UI::Shell::{
    FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FOFX_EARLYFAILURE, FileOperation, IFileOperation,
    IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, PCWSTR, Ref, Result as Answer, implement};
use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

/// Where each disk keeps what was thrown away, in a folder for every person.
const BIN: &str = "$Recycle.Bin";

/// The bin is on every disk, not in the home folder. Its things aren't listed one by one so far.
pub(crate) fn trash(home: &Path) -> PathBuf {
    home.ancestors().last().unwrap_or(home).join(BIN)
}

/// What the shell tells while it works.
#[implement(IFileOperationProgressSink)]
struct Watch {
    landed: Arc<Mutex<Option<PathBuf>>>,
}

fn place(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: the item is alive. The text is ours and has to be given back once it was copied.
    unsafe {
        let text = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = text.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        path
    }
}

impl IFileOperationProgressSink_Impl for Watch_Impl {
    fn StartOperations(&self) -> Answer<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Answer<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Answer<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<'_, IShellItem>) -> Answer<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Answer<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<'_, IShellItem>) -> Answer<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Answer<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<'_, IShellItem>, _: Ref<'_, IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<'_, IShellItem>) -> Answer<()> {
        Ok(())
    }
    /// The last moment to say no: without this mark the thing would be gone for good.
    fn PreDeleteItem(&self, flags: u32, _: Ref<'_, IShellItem>) -> Answer<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 { Err(E_ABORT.into()) } else { Ok(()) }
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<'_, IShellItem>, _: HRESULT, landed: Ref<'_, IShellItem>) -> Answer<()> {
        *self.landed.lock().unwrap_or_else(PoisonError::into_inner) = landed.as_ref().and_then(place);
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> Answer<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Ref<'_, IShellItem>) -> Answer<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Answer<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Answer<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Answer<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Answer<()> {
        Ok(())
    }
}

/// This thread's stay in the world of the shell.
struct Stay(bool);

impl Stay {
    fn begin() -> Self {
        // SAFETY: takes plain marks. A thread that is already there another way can still use the shell.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for Stay {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: ends what `begin` began on this thread, after everything made since is gone.
            unsafe { CoUninitialize() };
        }
    }
}

fn recycle(path: &Path) -> Answer<Option<PathBuf>> {
    let name = wide(path);
    let landed = Arc::default();
    let watch: IFileOperationProgressSink = Watch { landed: Arc::clone(&landed) }.into();
    let how = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING;
    // SAFETY: the calls are the ones Microsoft documents, on objects that live until the end. `name` ends in zero.
    let stopped = unsafe {
        let work: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        work.SetOperationFlags(FILEOPERATION_FLAGS(how.0) | FOFX_EARLYFAILURE)?;
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None::<&IBindCtx>)?;
        work.DeleteItem(&item, &watch)?;
        work.PerformOperations()?;
        work.GetAnyOperationsAborted()?.as_bool()
    };
    if stopped {
        return Err(E_ABORT.into());
    }
    let landed = landed.lock().unwrap_or_else(PoisonError::into_inner).take();
    Ok(landed)
}

pub(super) fn throw_away(path: &Path) -> Result<Option<PathBuf>, RemoveError> {
    const DENIED: i32 = 0x8007_0005_u32.cast_signed();
    /// Somebody has it open: `ERROR_SHARING_VIOLATION`, and the shell's own word for it.
    const IN_USE: [i32; 2] = [0x8007_0020_u32.cast_signed(), 0x8027_0027_u32.cast_signed()];
    let _stay = Stay::begin();
    recycle(path).map_err(|e| match e.code() {
        E_ABORT => RemoveError::NoRoom,
        code if code.0 == DENIED => RemoveError::NotAllowed,
        code if IN_USE.contains(&code.0) => RemoveError::InUse,
        _ => RemoveError::System(e.message()),
    })
}

/// The bin calls a thing `$RABC123.txt` and the note about it `$IABC123.txt`.
fn note_of(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?.strip_prefix("$R")?;
    Some(path.with_file_name(format!("$I{name}")))
}

/// Clears away the note about something that is no longer in the bin.
pub(super) fn forget_note(path: &Path) {
    if path.symlink_metadata().is_err()
        && let Some(note) = note_of(path)
    {
        let _ = std::fs::remove_file(note);
    }
}

/// Moves something on its disk, and fails when something else is in the way.
pub(super) fn move_if_free(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both end in zero and outlive the call. Without marks it neither replaces nor copies.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Windows can't do that in one step.
pub(super) fn trade(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Whether this is a person's folder in a disk's Recycle Bin. They are named by numbers like `S-1-5-21-…`.
pub(super) fn is_trash(folder: &Path) -> bool {
    let own = folder.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("S-1-5-21-"));
    own && folder
        .parent()
        .is_some_and(|bin| bin.file_name().is_some_and(|n| n.eq_ignore_ascii_case(BIN)) && bin.parent().is_some_and(|top| top.parent().is_none()))
}

/// Nothing is asked for with a password so far.
pub(super) fn may_ask_for(_: &Path) -> bool {
    false
}

/// Nothing here asks for a password to empty the Trash.
pub(super) fn barrier(_: &Path, _: u64, _: u32) -> Barrier {
    Barrier::None
}

/// Folders have no rights of this kind here.
pub(super) fn open_folders(_: &Path, _: u64) -> Result<(), RemoveError> {
    Ok(())
}

/// Only Macs have the Photos app.
pub(crate) fn delete_from_photos(_: &[&Path]) -> Result<(), RemoveError> {
    Err(RemoveError::OutsideRoot)
}

pub(crate) fn purgeable() -> u64 {
    0
}

pub(crate) fn free_purgeable(_: &Progress) -> u64 {
    0
}

/// Not asked of OneDrive so far.
pub(crate) fn leave_in_cloud(_: &Path, _: &Path, _: FileId) -> Result<(), RemoveError> {
    Err(RemoveError::NotInCloud)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bin_is_known_by_its_place() {
        let is = |path: &str| is_trash(Path::new(path));
        assert!(is(r"C:\$Recycle.Bin\S-1-5-21-1-2-3-1001") && is(r"D:\$RECYCLE.BIN\S-1-5-21-1-2-3-1001"));
        assert!(!is(r"C:\$Recycle.Bin") && !is(r"C:\Users\me\$Recycle.Bin\S-1-5-21-1") && !is(r"C:\$Recycle.Bin\S-1-5-18"));
        assert_eq!(note_of(Path::new(r"C:\$Recycle.Bin\S\$RABC123.txt")), Some(PathBuf::from(r"C:\$Recycle.Bin\S\$IABC123.txt")));
    }

    /// Uses the real bin, so it only runs on GitHub's machines, which are thrown away afterwards.
    #[test]
    fn what_is_thrown_away_can_be_put_back() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let home = crate::sys::real(t.path()).unwrap();
        for name in ["çöp 1.txt", "folder"] {
            let path = home.join(name);
            if name == "folder" {
                std::fs::create_dir(&path).unwrap()
            } else {
                std::fs::write(&path, "text").unwrap()
            }
            let id = FileId::of(&path).unwrap();
            let landed = crate::remove::move_to_trash(&path, &home, id).unwrap().expect("the shell says where it is");
            assert!(!path.exists() && landed.exists() && is_trash(landed.parent().unwrap()) && note_of(&landed).unwrap().exists(), "{}", landed.display());
            crate::remove::put_back(&landed, &path, id.ino).unwrap();
            assert!(path.exists() && !landed.exists() && !note_of(&landed).unwrap().exists());
            // Somebody may have made a new one meanwhile.
            let landed = crate::remove::move_to_trash(&path, &home, id).unwrap().unwrap();
            std::fs::write(&path, "new").unwrap();
            assert_eq!(crate::remove::put_back(&landed, &path, id.ino), Err(RemoveError::Taken));
            crate::remove::delete_from_trash(&landed, landed.parent().unwrap(), id).unwrap();
            assert!(!landed.exists() && std::fs::read_to_string(&path).unwrap() == "new");
            std::fs::remove_file(&path).unwrap();
        }
    }
}
