//! Apps that somebody changed after their maker had signed them. Cracked copies are made that way: the program is
//! patched, and since that breaks the maker's signature, somebody else signs it again.
use crate::apps::app_paths;
use crate::machine::Places;
use crate::progress::Progress;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSArray, NSDictionary, NSString, NSURL};
use rayon::prelude::*;
use std::ffi::c_void;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecStaticCodeCreateWithPath(path: *const c_void, flags: u32, code: *mut *mut AnyObject) -> i32;
    fn SecRequirementCreateWithString(text: *const c_void, flags: u32, rule: *mut *mut AnyObject) -> i32;
    fn SecStaticCodeCheckValidity(code: *const AnyObject, flags: u32, rule: *const AnyObject) -> i32;
    fn SecCodeCopySigningInformation(code: *const AnyObject, flags: u32, about: *mut *mut NSDictionary<NSString, AnyObject>) -> i32;
    fn SecCertificateCopySubjectSummary(certificate: *const AnyObject) -> *mut NSString;
}

/// Everybody whom Apple gave a certificate, and Apple itself.
const KNOWN_TO_APPLE: &str = "anchor apple generic";
/// Only who signed counts here, so neither the program nor its pictures have to be read.
const ONLY_THE_SIGNATURE: u32 = 1 << 1 | 1 << 2;
const WITH_CERTIFICATES: u32 = 1 << 1;
/// The signature is whole, but it isn't from somebody Apple knows.
const FROM_SOMEBODY_ELSE: i32 = -67050;
/// The same, with a certificate that somebody made up.
const MADE_UP: i32 = -2_147_409_622;

/// Whether the app still carries what only an app signed by its maker gets: the note that Apple checked it, the receipt
/// of the App Store, or what lets it use Apple's services.
fn was_signed_by_its_maker(app: &Path) -> bool {
    let contents = app.join("Contents");
    let mut start = [0; 4];
    let checked = std::fs::File::open(contents.join("CodeResources")).and_then(|mut f| f.read_exact(&mut start)).is_ok() && start == *b"s8ch";
    checked || contents.join("_MASReceipt/receipt").is_file() || contents.join("embedded.provisionprofile").is_file()
}

/// Who signed an app if Apple doesn't know them. The name is empty if they gave none. `None` also when nobody can say:
/// a certificate that ran out or a broken file says nothing about a stranger.
fn stranger(app: &Path) -> Option<String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(app.to_str()?));
    let text = NSString::from_str(KNOWN_TO_APPLE);
    // SAFETY: the arguments are the ones Apple documents; addresses and texts are the same objects in both worlds. What
    // "Create" and "Copy" hand over has to be released, which `Retained` does; it takes null for nothing.
    unsafe {
        let (mut code, mut rule, mut about) = (null_mut(), null_mut(), null_mut());
        SecStaticCodeCreateWithPath((&raw const *url).cast(), 0, &raw mut code);
        let code = Retained::from_raw(code)?;
        SecRequirementCreateWithString((&raw const *text).cast(), 0, &raw mut rule);
        let rule = Retained::from_raw(rule)?;
        if !matches!(SecStaticCodeCheckValidity(&raw const *code, ONLY_THE_SIGNATURE, &raw const *rule), FROM_SOMEBODY_ELSE | MADE_UP) {
            return None;
        }
        SecCodeCopySigningInformation(&raw const *code, WITH_CERTIFICATES, &raw mut about);
        let first = Retained::from_raw(about)
            .and_then(|about| about.objectForKey(&NSString::from_str("certificates")))
            .and_then(|list| list.downcast::<NSArray>().ok())
            .and_then(|list| list.firstObject());
        let name = first.and_then(|certificate| Retained::from_raw(SecCertificateCopySubjectSummary(&raw const *certificate)));
        Some(name.map(|n| n.to_string()).unwrap_or_default())
    }
}

/// The apps that were changed, and who signed them since.
pub(crate) fn find(places: &Places, progress: &Progress) -> Vec<(PathBuf, String)> {
    let look = |(app, _): (PathBuf, PathBuf)| {
        if progress.is_stopped() || !was_signed_by_its_maker(&app) {
            return None;
        }
        progress.look_at(&app.to_string_lossy());
        stranger(&app).map(|by| (app, by))
    };
    app_paths(places).into_par_iter().filter_map(look).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    #[test]
    fn an_app_signed_by_a_stranger_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let home = crate::sys::real(dir.path()).unwrap();
        let apps = home.join("Applications");
        fs::create_dir_all(&apps).unwrap();
        let app = |name: &str| {
            let app = apps.join(name);
            let done = Command::new("/bin/cp").args(["-R", "/System/Applications/Stickies.app"]).arg(&app).status().unwrap();
            assert!(done.success());
            app
        };
        let sign = |app: &Path| {
            let done = Command::new("/usr/bin/codesign").args(["--force", "-s", "-"]).arg(app).output().unwrap();
            assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        };
        let ticket = |app: &Path| fs::write(app.join("Contents/CodeResources"), b"s8ch and more").unwrap();
        let (whole, changed, own) = (app("Whole.app"), app("Changed.app"), app("Own.app"));
        // One that a person built and signed for themselves never had another maker.
        sign(&changed);
        sign(&own);
        ticket(&whole);
        ticket(&changed);
        fs::create_dir_all(apps.join("Empty.app/Contents")).unwrap();
        ticket(&apps.join("Empty.app"));
        assert!(!was_signed_by_its_maker(&own) && stranger(&own).is_some());
        assert_eq!(find(&Places::of(home), &Progress::default()), [(changed, String::new())]);
    }

    /// Only looks. Prints what it finds on this Mac.
    #[test]
    #[ignore = "looks at the apps of this Mac"]
    fn the_apps_of_this_mac() {
        let start = std::time::Instant::now();
        let found = find(&Places::of(std::env::home_dir().unwrap().canonicalize().unwrap()), &Progress::default());
        println!("{found:#?} in {:?}", start.elapsed());
    }
}
