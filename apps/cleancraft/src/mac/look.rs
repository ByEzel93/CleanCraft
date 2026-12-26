//! Quick Look, and other small things only macOS can do for the window.
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, class, define_class, msg_send};
use objc2_app_kit::{NSColor, NSColorSpace, NSSound, NSWorkspace};
use objc2_foundation::{NSInteger, NSString, NSURL};
use std::cell::RefCell;
use std::path::Path;

#[link(name = "Quartz", kind = "framework")]
unsafe extern "C" {}

thread_local! {
    /// The panel doesn't keep its source, so it is kept here.
    static SOURCE: RefCell<Option<Retained<Source>>> = const { RefCell::new(None) };
}

define_class!(
    /// Hands the panel its one file.
    // SAFETY: NSObject has no rules for subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<NSURL>]
    struct Source;

    impl Source {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn count(&self, _panel: &AnyObject) -> NSInteger {
            1
        }

        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(&self, _panel: &AnyObject, _index: NSInteger) -> Retained<NSURL> {
            objc2::DefinedClass::ivars(self).clone()
        }
    }
);

/// Shows a file in macOS's own preview panel.
pub fn preview(path: &Path) {
    let (Some(main), Some(text)) = (MainThreadMarker::new(), path.to_str()) else { return };
    let source = Source::alloc(main).set_ivars(NSURL::fileURLWithPath(&NSString::from_str(text)));
    // SAFETY: a plain init of NSObject.
    let source: Retained<Source> = unsafe { msg_send![super(source), init] };
    // SAFETY: the panel is used on the main thread, and SOURCE keeps the object it points to until it is replaced.
    unsafe {
        let panel: Option<Retained<AnyObject>> = msg_send![class!(QLPreviewPanel), sharedPreviewPanel];
        let Some(panel) = panel else { return };
        let _: () = msg_send![&panel, setDataSource: &*source];
        SOURCE.with(|s| *s.borrow_mut() = Some(source));
        let _: () = msg_send![&panel, reloadData];
        let _: () = msg_send![&panel, makeKeyAndOrderFront: None::<&AnyObject>];
    }
}

pub fn chime() {
    if let Some(sound) = NSSound::soundNamed(&NSString::from_str("Glass")) {
        sound.play();
    }
}

/// Whether macOS is set to move less.
pub fn wants_calm() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Lets the app start without coming to the front.
pub fn stay_behind() -> Option<eframe::EventLoopBuilderHook> {
    use egui_winit::winit::platform::macos::EventLoopBuilderExtMacOS;
    Some(Box::new(|builder| {
        builder.with_activate_ignoring_other_apps(false);
    }))
}

/// The colour that is set for picked things in macOS.
pub fn accent() -> Option<[f32; 3]> {
    let color = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some([color.redComponent(), color.greenComponent(), color.blueComponent()].map(|c| c as f32))
}
