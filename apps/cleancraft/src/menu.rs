//! CleanCraft in the menu bar. Closed it costs nothing: the numbers are read only while somebody looks at them.
use cleancraft_engine::{Prefs, Speed, Vitals, test_speed, vitals};
use cleancraft_ui_egui::menu::{Choice, Row, Test, rows};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusItem};
use objc2_foundation::{NSInteger, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer};
use std::cell::{Cell, RefCell};
use std::mem::discriminant;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const CHOICES: [Choice; 8] = [Choice::Renew, Choice::Open, Choice::SmartCare, Choice::Trash, Choice::Memory, Choice::Speed, Choice::Settings, Choice::Quit];
/// How long numbers stand before they are read again.
const PAUSE: Duration = Duration::from_secs(2);

struct Inside {
    home: PathBuf,
    ctx: egui::Context,
    chosen: Cell<Option<Choice>>,
    /// Runs while the menu is open.
    timer: RefCell<Option<Retained<NSTimer>>>,
    reading: RefCell<Option<Receiver<Vitals>>>,
    read_at: Cell<Option<Instant>>,
    /// The numbers that are shown.
    last: RefCell<Option<Vitals>>,
    test: Cell<Test>,
    testing: RefCell<Option<Receiver<Option<Speed>>>>,
    shown: RefCell<Vec<Row>>,
    newer: RefCell<Option<String>>,
    menu: Retained<NSMenu>,
}

/// A symbol of macOS. There is none without a name.
fn symbol_image(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Inside]
    struct Keeper;

    unsafe impl NSObjectProtocol for Keeper {}

    unsafe impl NSMenuDelegate for Keeper {
        #[unsafe(method(menuWillOpen:))]
        fn opens(&self, _menu: &NSMenu) {
            self.look();
            let target: &AnyObject = self;
            // SAFETY: `tick:` takes the timer. The timer keeps this object until `closed` stops it.
            let timer = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(0.1, target, sel!(tick:), None, true) };
            // An open menu has a mode of its own, which is one of the common ones.
            // SAFETY: the mode is a constant of macOS.
            unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
            if let Some(old) = self.ivars().timer.replace(Some(timer)) {
                old.invalidate();
            }
        }

        #[unsafe(method(menuDidClose:))]
        fn closed(&self, _menu: &NSMenu) {
            if let Some(timer) = self.ivars().timer.take() {
                timer.invalidate();
            }
        }
    }

    impl Keeper {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: &NSTimer) {
            self.look();
        }

        #[unsafe(method(chose:))]
        fn chose(&self, item: &NSMenuItem) {
            match usize::try_from(item.tag()).ok().and_then(|n| CHOICES.get(n)).copied() {
                Some(Choice::Speed) => self.test_speed(),
                choice => self.ivars().chosen.set(choice),
            }
            self.ivars().ctx.request_repaint();
        }
    }
);

impl Keeper {
    /// Shows new numbers if there are any, and has them read again when they are old.
    fn look(&self) {
        let inside = self.ivars();
        let fresh = inside.reading.borrow().as_ref().and_then(|r| r.try_recv().ok());
        if let Some(now) = fresh {
            inside.reading.take();
            inside.read_at.set(Some(Instant::now()));
            let before = inside.last.replace(Some(now.clone()));
            self.fill(rows(&now, before.as_ref(), inside.test.get(), &Prefs::load(&inside.home), inside.newer.borrow().as_deref()));
        }
        if inside.reading.borrow().is_none() && inside.read_at.get().is_none_or(|at| at.elapsed() >= PAUSE) {
            let (send, receive) = channel();
            let home = inside.home.clone();
            // Nobody waits for the numbers any more when the menu is gone.
            std::thread::spawn(move || drop(send.send(vitals(&home))));
            inside.reading.replace(Some(receive));
        }
    }

    fn test_speed(&self) {
        let inside = self.ivars();
        let (send, receive) = channel();
        let waker = inside.ctx.clone();
        std::thread::spawn(move || {
            // The menu may be switched off meanwhile.
            let _ = send.send(test_speed());
            waker.request_repaint();
        });
        inside.testing.replace(Some(receive));
        inside.test.set(Test::Running);
        self.fill(rows(&inside.last.borrow().clone().unwrap_or_default(), None, Test::Running, &Prefs::load(&inside.home), inside.newer.borrow().as_deref()));
    }

    /// Lines of the same kind only get their new text, so the one under the mouse stays lit.
    fn fill(&self, rows: Vec<Row>) {
        let menu = &self.ivars().menu;
        let mut shown = self.ivars().shown.borrow_mut();
        let kind = |r: &Row| if let Row::Do(choice, _) = r { (discriminant(r), Some(*choice)) } else { (discriminant(r), None) };
        if shown.len() == rows.len() && shown.iter().zip(&rows).all(|(a, b)| kind(a) == kind(b)) {
            for (n, row) in rows.iter().enumerate().filter(|(n, row)| shown.get(*n) != Some(*row)) {
                if let (Row::Fact(_, text) | Row::Do(_, text), Some(item)) = (row, menu.itemAtIndex(n as NSInteger)) {
                    item.setTitle(&NSString::from_str(text));
                    // The first line changes its sign with what it says.
                    if let Row::Fact(symbol, _) = row {
                        item.setImage(symbol_image(symbol).as_deref());
                    }
                }
            }
        } else {
            menu.removeAllItems();
            rows.iter().for_each(|row| menu.addItem(&self.item(row)));
        }
        *shown = rows;
    }

    fn item(&self, row: &Row) -> Retained<NSMenuItem> {
        let main = self.mtm();
        let item = NSMenuItem::new(main);
        match row {
            Row::Line => return NSMenuItem::separatorItem(main),
            Row::Head(text) => return NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(text), main),
            Row::Fact(symbol, text) => {
                item.setTitle(&NSString::from_str(text));
                item.setImage(symbol_image(symbol).as_deref());
                item.setEnabled(false);
            }
            Row::Do(choice, text) => {
                item.setTitle(&NSString::from_str(text));
                item.setTag(CHOICES.iter().position(|c| c == choice).unwrap_or_default() as NSInteger);
                let target: &AnyObject = self;
                // SAFETY: the menu item doesn't keep its target, which lives as long as the menu does; `chose:` takes one object.
                unsafe {
                    item.setTarget(Some(target));
                    item.setAction(Some(sel!(chose:)));
                }
            }
        }
        item
    }
}

pub struct MenuBar {
    item: Retained<NSStatusItem>,
    keeper: Retained<Keeper>,
}

impl MenuBar {
    pub fn new(home: PathBuf, ctx: egui::Context) -> Option<Self> {
        let main = MainThreadMarker::new()?;
        let menu = NSMenu::new(main);
        menu.setAutoenablesItems(false);
        let inside = Inside {
            home,
            ctx,
            chosen: Cell::new(None),
            timer: RefCell::default(),
            reading: RefCell::default(),
            read_at: Cell::new(None),
            last: RefCell::default(),
            test: Cell::default(),
            testing: RefCell::default(),
            shown: RefCell::default(),
            newer: RefCell::default(),
            menu: menu.clone(),
        };
        let keeper = Keeper::alloc(main).set_ivars(inside);
        // SAFETY: a plain init of NSObject.
        let keeper: Retained<Keeper> = unsafe { msg_send![super(keeper), init] };
        // Until the first numbers are there.
        keeper.fill(rows(&Vitals::default(), None, Test::Never, &Prefs::default(), None));
        // -2 is NSSquareStatusItemLength.
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(-2.0);
        let name = NSString::from_str("CleanCraft");
        let picture = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str("sparkles"), Some(&name));
        item.button(main)?.setImage(picture.as_deref());
        menu.setDelegate(Some(ProtocolObject::from_ref(&*keeper)));
        item.setMenu(Some(&menu));
        Some(Self { item, keeper })
    }

    /// What was chosen since the last time somebody asked.
    pub fn take(&self) -> Option<Choice> {
        self.keeper.ivars().chosen.take()
    }

    /// Which newer CleanCraft the menu offers.
    pub fn offer(&self, newer: Option<&str>) {
        if self.keeper.ivars().newer.borrow().as_deref() != newer {
            self.keeper.ivars().newer.replace(newer.map(str::to_owned));
        }
    }

    /// How fast the connection is, once, when a test has ended.
    pub fn take_speed(&self) -> Option<Option<Speed>> {
        let inside = self.keeper.ivars();
        let speed = inside.testing.borrow().as_ref()?.try_recv().ok()?;
        inside.testing.take();
        inside.test.set(Test::Done(speed));
        Some(speed)
    }
}

impl Drop for MenuBar {
    fn drop(&mut self) {
        self.item.setMenu(None);
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

/// Hides the window. A click on the Dock or a choice in the menu brings it back.
pub fn hide() {
    if let Some(main) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main).hide(None);
    }
}

/// Takes the icon out of the Dock while the app is hidden and only in the menu bar, if that is wanted.
pub fn tend_dock(stays: bool) {
    let Some(main) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(main);
    let wanted = if app.isHidden() && !stays { NSApplicationActivationPolicy::Accessory } else { NSApplicationActivationPolicy::Regular };
    if app.activationPolicy() != wanted {
        app.setActivationPolicy(wanted);
    }
}

pub fn show() {
    if let Some(main) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(main);
        app.unhide(None);
        app.activate();
    }
}
