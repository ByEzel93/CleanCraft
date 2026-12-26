//! The menus beside the Apple logo. The window library makes one of its own, in English and without the settings; this
//! takes its place. The words and what they do are in `cleancraft_ui_egui::menu`.
use cleancraft_ui_egui::menu::{Choice, Entry, Kind, Menu, Native};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as Keys, NSMenu, NSMenuItem};
use objc2_foundation::{NSInteger, NSString};
use std::cell::{Cell, RefCell};

struct Inside {
    ctx: egui::Context,
    chosen: Cell<Option<Choice>>,
    /// What the items do; each has its place in here as its tag.
    choices: RefCell<Vec<Choice>>,
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Inside]
    struct Keeper;

    unsafe impl NSObjectProtocol for Keeper {}

    impl Keeper {
        #[unsafe(method(chose:))]
        fn chose(&self, item: &NSMenuItem) {
            let choice = usize::try_from(item.tag()).ok().and_then(|n| self.ivars().choices.borrow().get(n).copied());
            self.ivars().chosen.set(choice);
            self.ivars().ctx.request_repaint();
        }
    }
);

/// What macOS does by itself, and the keys that go with ⌘.
fn action(native: Native) -> (Sel, Keys) {
    match native {
        Native::Hide => (sel!(hide:), Keys::Command),
        Native::HideOthers => (sel!(hideOtherApplications:), Keys::Command | Keys::Option),
        Native::ShowAll => (sel!(unhideAllApplications:), Keys::Command),
        Native::Quit => (sel!(terminate:), Keys::Command),
        Native::Close => (sel!(performClose:), Keys::Command),
        Native::Minimize => (sel!(performMiniaturize:), Keys::Command),
        Native::Zoom => (sel!(performZoom:), Keys::Command),
        Native::AllToFront => (sel!(arrangeInFront:), Keys::Command),
    }
}

impl Keeper {
    fn item(&self, app: &NSApplication, entry: &Entry) -> Retained<NSMenuItem> {
        let main = self.mtm();
        let item = NSMenuItem::new(main);
        let (Entry::Do(_, text, _) | Entry::Native(_, text, _) | Entry::Services(text)) = entry else {
            return NSMenuItem::separatorItem(main);
        };
        item.setTitle(&NSString::from_str(text));
        if let Entry::Do(_, _, Some(key)) | Entry::Native(_, _, Some(key)) = entry {
            item.setKeyEquivalent(&NSString::from_str(&key.to_string()));
        }
        match entry {
            Entry::Do(choice, ..) => {
                let mut choices = self.ivars().choices.borrow_mut();
                item.setTag(choices.len() as NSInteger);
                choices.push(*choice);
                let target: &AnyObject = self;
                // SAFETY: the item doesn't keep its target, which lives as long as `Bar`; `chose:` takes one object.
                unsafe {
                    item.setTarget(Some(target));
                    item.setAction(Some(sel!(chose:)));
                }
            }
            Entry::Native(native, ..) => {
                let (action, keys) = action(*native);
                // SAFETY: these are actions of NSApplication and NSWindow. Without a target macOS finds the one that takes it.
                unsafe { item.setAction(Some(action)) };
                item.setKeyEquivalentModifierMask(keys);
            }
            Entry::Services(_) => {
                let services = NSMenu::new(main);
                item.setSubmenu(Some(&services));
                app.setServicesMenu(Some(&services));
            }
            Entry::Line => {}
        }
        item
    }

    fn fill(&self, menus: &[Menu]) {
        let main = self.mtm();
        let app = NSApplication::sharedApplication(main);
        self.ivars().choices.borrow_mut().clear();
        let bar = NSMenu::new(main);
        for one in menus {
            let title = NSString::from_str(&one.title);
            let menu = NSMenu::new(main);
            menu.setTitle(&title);
            one.entries.iter().for_each(|entry| menu.addItem(&self.item(&app, entry)));
            let item = NSMenuItem::new(main);
            item.setTitle(&title);
            item.setSubmenu(Some(&menu));
            bar.addItem(&item);
            match one.kind {
                Kind::Windows => app.setWindowsMenu(Some(&menu)),
                Kind::Help => app.setHelpMenu(Some(&menu)),
                Kind::Plain => {}
            }
        }
        app.setMainMenu(Some(&bar));
    }
}

pub struct Bar {
    keeper: Retained<Keeper>,
    shown: Vec<Menu>,
}

impl Bar {
    pub fn new(ctx: egui::Context) -> Option<Self> {
        let main = MainThreadMarker::new()?;
        let keeper = Keeper::alloc(main).set_ivars(Inside { ctx, chosen: Cell::default(), choices: RefCell::default() });
        // SAFETY: a plain init of NSObject.
        let keeper: Retained<Keeper> = unsafe { msg_send![super(keeper), init] };
        Some(Self { keeper, shown: Vec::new() })
    }

    /// Shows these menus, unless they are there already. The language may have changed.
    pub fn show(&mut self, menus: Vec<Menu>) {
        if self.shown != menus {
            self.keeper.fill(&menus);
            self.shown = menus;
        }
    }

    /// What was chosen since the last time somebody asked.
    pub fn take(&self) -> Option<Choice> {
        self.keeper.ivars().chosen.take()
    }
}
