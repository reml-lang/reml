//! アプリケーションバンドルの通知権限を確認し、UserNotificationsへ届ける。

use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::{NSBundle, NSError, NSString, NSUUID};

use super::super::{GuiError, GuiErrorKind, Notification};

#[link(name = "UserNotifications", kind = "framework")]
unsafe extern "C" {
    static UNErrorDomain: &'static NSString;
}

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(3);
const NOT_DETERMINED: isize = 0;
const DENIED: isize = 1;
const AUTHORIZED: isize = 2;
const PROVISIONAL: isize = 3;
const NOTIFICATIONS_NOT_ALLOWED: isize = 1;

pub(in crate::profile_gui) fn notify(notification: &Notification) -> Result<(), GuiError> {
    super::require_session()?;
    let bundle = NSBundle::mainBundle();
    let is_application = bundle
        .bundleURL()
        .pathExtension()
        .is_some_and(|kind| *kind == *NSString::from_str("app"));
    if bundle.bundleIdentifier().is_none() || !is_application {
        return Err(GuiError::new(
            GuiErrorKind::Unavailable,
            "profile.gui.notification_bundle_required",
            "システム通知には識別子を持つmacOSアプリケーションバンドルが必要です。",
        ));
    }

    // クラスとselectorはUserNotificationsのSDK宣言に揃える。通常のCLIからは
    // currentNotificationCenterを呼び出さず、OSの許可ダイアログは実行しない。
    let class = notification_class(c"UNUserNotificationCenter")?;
    let center: Retained<AnyObject> = unsafe {
        let center: Option<Retained<AnyObject>> = msg_send![class, currentNotificationCenter];
        center.ok_or_else(provider_failure)?
    };
    match authorization_status(&center)? {
        NOT_DETERMINED | DENIED => return Err(denied()),
        AUTHORIZED | PROVISIONAL => {}
        _ => return Err(provider_failure()),
    }

    let content_class = notification_class(c"UNMutableNotificationContent")?;
    let request_class = notification_class(c"UNNotificationRequest")?;
    let title = NSString::from_str(&notification.title);
    let body = NSString::from_str(&notification.body);
    let identifier = NSUUID::UUID().UUIDString();
    let (sent, result) = mpsc::channel();
    let callback = RcBlock::new(move |error: *mut NSError| {
        let outcome = match unsafe { error.as_ref() } {
            None => Ok(()),
            Some(error)
                if error.code() == NOTIFICATIONS_NOT_ALLOWED
                    && *error.domain() == *unsafe { UNErrorDomain } =>
            {
                Err(denied())
            }
            Some(_) => Err(provider_failure()),
        };
        let _ = sent.send(outcome);
    });
    unsafe {
        let content: Option<Retained<AnyObject>> = msg_send![content_class, new];
        let content = content.ok_or_else(provider_failure)?;
        let _: () = msg_send![&*content, setTitle: &*title];
        let _: () = msg_send![&*content, setBody: &*body];
        let request: Option<Retained<AnyObject>> = msg_send![
            request_class,
            requestWithIdentifier: &*identifier,
            content: &*content,
            trigger: Option::<&AnyObject>::None,
        ];
        let request = request.ok_or_else(provider_failure)?;
        let _: () = msg_send![&*center, addNotificationRequest: &*request, withCompletionHandler: &*callback];
    }
    result
        .recv_timeout(RESPONSE_TIMEOUT)
        .map_err(|_| response_unavailable())?
}

fn authorization_status(center: &AnyObject) -> Result<isize, GuiError> {
    let (sent, result) = mpsc::channel();
    let callback = RcBlock::new(move |settings: NonNull<AnyObject>| {
        // SDKのblock引数は非nullのUNNotificationSettingsである。
        let status: isize = unsafe { msg_send![settings.as_ref(), authorizationStatus] };
        let _ = sent.send(status);
    });
    unsafe {
        let _: () = msg_send![center, getNotificationSettingsWithCompletionHandler: &*callback];
    }
    result
        .recv_timeout(RESPONSE_TIMEOUT)
        .map_err(|_| response_unavailable())
}

fn notification_class(name: &std::ffi::CStr) -> Result<&'static AnyClass, GuiError> {
    AnyClass::get(name).ok_or_else(provider_failure)
}

fn denied() -> GuiError {
    GuiError::new(
        GuiErrorKind::Denied,
        "profile.gui.notification_denied",
        "macOSからアプリケーションの通知が許可されていません。",
    )
}

fn response_unavailable() -> GuiError {
    GuiError::new(
        GuiErrorKind::Unavailable,
        "profile.gui.notification_response_unavailable",
        "macOSから通知要求への応答を確認できませんでした。",
    )
}

fn provider_failure() -> GuiError {
    GuiError::new(
        GuiErrorKind::ProviderFailure,
        "profile.gui.notification_failure",
        "macOSが通知要求を受け付けられませんでした。",
    )
}
