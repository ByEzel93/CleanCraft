//! Notifications of macOS. They need a real app: a bare program has no name to show them under.
use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions, UNNotificationRequest, UNNotificationResponse,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use std::cell::RefCell;

struct Inside {
    ctx: egui::Context,
    /// The number of the notification somebody clicked.
    answered: RefCell<Option<usize>>,
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Inside]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl UNUserNotificationCenterDelegate for Listener {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn answered(&self, _center: &UNUserNotificationCenter, response: &UNNotificationResponse, done: &Block<dyn Fn()>) {
            let name = response.notification().request().identifier().to_string();
            self.ivars().answered.replace(name.parse().ok());
            self.ivars().ctx.request_repaint();
            done.call(());
        }

        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn shows(&self, _center: &UNUserNotificationCenter, _it: &UNNotification, done: &Block<dyn Fn(UNNotificationPresentationOptions)>) {
            done.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
        }
    }
);

pub struct Notices {
    center: Retained<UNUserNotificationCenter>,
    listener: Retained<Listener>,
    next: usize,
}

impl Notices {
    /// `None` outside of an app.
    pub fn new(ctx: egui::Context) -> Option<Self> {
        let main = MainThreadMarker::new()?;
        NSBundle::mainBundle().bundleIdentifier()?;
        let center = UNUserNotificationCenter::currentNotificationCenter();
        let listener = Listener::alloc(main).set_ivars(Inside { ctx, answered: RefCell::default() });
        // SAFETY: a plain init of NSObject.
        let listener: Retained<Listener> = unsafe { msg_send![super(listener), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*listener)));
        Some(Self { center, listener, next: 0 })
    }

    /// Shows a notification and returns its number. macOS asks the person once whether it may.
    pub fn show(&mut self, [title, body]: &[String; 2]) -> usize {
        let number = self.next;
        self.next += 1;
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&number.to_string()), &content, None);
        let center = self.center.clone();
        let send = RcBlock::new(move |allowed: Bool, _: *mut NSError| {
            if allowed.as_bool() {
                center.addNotificationRequest_withCompletionHandler(&request, None);
            }
        });
        self.center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &send);
        number
    }

    pub fn take_answer(&self) -> Option<usize> {
        self.listener.ivars().answered.take()
    }
}
