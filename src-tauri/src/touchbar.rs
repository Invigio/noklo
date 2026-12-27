//! macOS MacBook Pro Touch Bar Control Strip integration.
//!
//! Places a compact live pill in the always-visible Control Strip (right side of the Touch Bar) so usage & limits
//! stay visible regardless of the focused app. Tapping the pill expands a modal Touch Bar showing each active
//! tool's live quota and today's spend.
//!
//! Uses `DFRFoundation.framework` loaded dynamically via `dlopen` (only when `cfg(all(target_os = "macos", not(feature = "mas")))`).
//! On Macs without Touch Bar hardware/frameworks, on Linux/Windows, or with `--features mas`, every call is a clean no-op.

#[cfg(all(target_os = "macos", not(feature = "mas")))]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, AnyProtocol, NSObject, Sel};
    use objc2::{msg_send, sel, ClassType};
    use std::cell::RefCell;
    use std::ffi::{c_char, c_void};
    use std::sync::Once;
    use tauri::AppHandle;

    const ITEM_ID: &str = "io.github.noklo.controlstrip";
    const BAR_PREFIX: &str = "io.github.noklo.tb.";
    const DFR_PATH: &[u8] = b"/System/Library/PrivateFrameworks/DFRFoundation.framework/DFRFoundation\0";
    const NS_UTF8_STRING_ENCODING: usize = 4;

    type SetPresenceFn = unsafe extern "C" fn(*const AnyObject, bool);
    type ShowsCloseFn = unsafe extern "C" fn(bool);

    struct DfrApi {
        set_presence: SetPresenceFn,
        shows_close: Option<ShowsCloseFn>,
    }

    struct TbState {
        dfr: Option<DfrApi>,
        target: Option<Retained<AnyObject>>,
        _strip_item: Option<Retained<AnyObject>>,
        strip_btn: Option<Retained<AnyObject>>,
        modal_bar: Option<Retained<AnyObject>>,
        items: Vec<String>,
        present: bool,
        last_pill: String,
    }

    thread_local! {
        static STATE: RefCell<Option<TbState>> = const { RefCell::new(None) };
    }

    static REGISTER_TARGET: Once = Once::new();

    unsafe fn ns_string(s: &str) -> Option<Retained<AnyObject>> {
        let cls = AnyClass::get(c"NSString")?;
        let alloc: *mut AnyObject = msg_send![cls, alloc];
        if alloc.is_null() {
            return None;
        }
        let obj: *mut AnyObject = msg_send![
            alloc,
            initWithBytes: s.as_ptr() as *const c_void,
            length: s.len(),
            encoding: NS_UTF8_STRING_ENCODING,
        ];
        Retained::from_raw(obj)
    }

    unsafe fn load_dfr() -> Option<DfrApi> {
        let handle = libc::dlopen(DFR_PATH.as_ptr() as *const c_char, libc::RTLD_LAZY);
        if handle.is_null() {
            return None;
        }
        let sym = libc::dlsym(handle, c"DFRElementSetControlStripPresenceForIdentifier".as_ptr());
        if sym.is_null() {
            return None;
        }
        let close_sym = libc::dlsym(handle, c"DFRSystemModalShowsCloseBoxWhenFrontMost".as_ptr());
        let set_presence: SetPresenceFn = std::mem::transmute(sym);
        let shows_close: Option<ShowsCloseFn> = if close_sym.is_null() {
            None
        } else {
            Some(std::mem::transmute::<*mut c_void, ShowsCloseFn>(close_sym))
        };
        Some(DfrApi { set_presence, shows_close })
    }

    unsafe fn build_modal_bar(target: &AnyObject, items: &[String]) -> Option<Retained<AnyObject>> {
        let tb_cls = AnyClass::get(c"NSTouchBar")?;
        let arr_cls = AnyClass::get(c"NSMutableArray")?;
        let bar: Retained<AnyObject> = msg_send![tb_cls, new];
        let _: () = msg_send![&*bar, setDelegate: target];
        let ids: Retained<AnyObject> = msg_send![arr_cls, array];
        for i in 0..items.len().min(8) {
            if let Some(id_ns) = ns_string(&format!("{BAR_PREFIX}{i}")) {
                let _: () = msg_send![&*ids, addObject: &*id_ns];
            }
        }
        let _: () = msg_send![&*bar, setDefaultItemIdentifiers: &*ids];
        Some(bar)
    }

    extern "C" {
        fn objc_allocateClassPair(superclass: *const AnyClass, name: *const c_char, extra_bytes: usize) -> *mut AnyClass;
        fn class_addMethod(cls: *mut AnyClass, name: Sel, imp: *const c_void, types: *const c_char) -> i8;
        fn class_addProtocol(cls: *mut AnyClass, protocol: *const AnyProtocol) -> i8;
        fn objc_registerClassPair(cls: *mut AnyClass);
    }

    unsafe extern "C-unwind" fn on_pill_tap(_this: *mut AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
        STATE.with(|cell| {
            let mut guard = cell.borrow_mut();
            let Some(st) = guard.as_mut() else { return };
            let Some(target) = st.target.as_ref() else { return };
            let Some(bar) = build_modal_bar(target, &st.items) else { return };
            let Some(ident) = ns_string(ITEM_ID) else { return };
            let Some(tb_cls) = AnyClass::get(c"NSTouchBar") else { return };
            let sel_new = sel!(presentSystemModalTouchBar:systemTrayItemIdentifier:);
            let sel_old = sel!(presentSystemModalFunctionBar:systemTrayItemIdentifier:);
            let has_new: bool = msg_send![tb_cls, respondsToSelector: sel_new];
            if has_new {
                let _: () = msg_send![tb_cls, presentSystemModalTouchBar: &*bar, systemTrayItemIdentifier: &*ident];
            } else {
                let has_old: bool = msg_send![tb_cls, respondsToSelector: sel_old];
                if has_old {
                    let _: () = msg_send![tb_cls, presentSystemModalFunctionBar: &*bar, systemTrayItemIdentifier: &*ident];
                }
            }
            st.modal_bar = Some(bar);
        });
    }

    unsafe extern "C-unwind" fn make_item(
        _this: *mut AnyObject,
        _cmd: Sel,
        _bar: *mut AnyObject,
        identifier: *mut AnyObject,
    ) -> *mut AnyObject {
        if identifier.is_null() {
            return std::ptr::null_mut();
        }
        let utf8: *const c_char = msg_send![identifier, UTF8String];
        if utf8.is_null() {
            return std::ptr::null_mut();
        }
        let id_str = std::ffi::CStr::from_ptr(utf8).to_string_lossy();
        let Some(idx_s) = id_str.strip_prefix(BAR_PREFIX) else { return std::ptr::null_mut() };
        let Ok(idx) = idx_s.parse::<usize>() else { return std::ptr::null_mut() };
        let text = STATE.with(|cell| {
            cell.borrow().as_ref().and_then(|st| st.items.get(idx).cloned()).unwrap_or_default()
        });
        let Some(item_cls) = AnyClass::get(c"NSCustomTouchBarItem") else { return std::ptr::null_mut() };
        let Some(tf_cls) = AnyClass::get(c"NSTextField") else { return std::ptr::null_mut() };
        let Some(ns_text) = ns_string(&text) else { return std::ptr::null_mut() };
        let alloc: *mut AnyObject = msg_send![item_cls, alloc];
        if alloc.is_null() {
            return std::ptr::null_mut();
        }
        let item: *mut AnyObject = msg_send![alloc, initWithIdentifier: identifier];
        if item.is_null() {
            return std::ptr::null_mut();
        }
        let label: *mut AnyObject = msg_send![tf_cls, labelWithString: &*ns_text];
        if !label.is_null() {
            let _: () = msg_send![item, setView: label];
        }
        item
    }

    unsafe fn target_class() -> Option<&'static AnyClass> {
        REGISTER_TARGET.call_once(|| {
            let cls = objc_allocateClassPair(NSObject::class() as *const AnyClass, c"NokloTouchBarTarget".as_ptr(), 0);
            if !cls.is_null() {
                let tap_imp: unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) = on_pill_tap;
                let item_imp: unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject) -> *mut AnyObject = make_item;
                let _ = class_addMethod(cls, sel!(nokloToggleBar:), tap_imp as *const c_void, c"v@:@".as_ptr());
                let _ = class_addMethod(cls, sel!(touchBar:makeItemForIdentifier:), item_imp as *const c_void, c"@@:@@".as_ptr());
                if let Some(proto) = AnyProtocol::get(c"NSTouchBarDelegate") {
                    let _ = class_addProtocol(cls, proto as *const AnyProtocol);
                }
                objc_registerClassPair(cls);
            }
        });
        AnyClass::get(c"NokloTouchBarTarget")
    }

    unsafe fn ensure_state() -> bool {
        STATE.with(|cell| {
            if cell.borrow().is_some() {
                return cell.borrow().as_ref().is_some_and(|s| s.dfr.is_some());
            }
            let dfr = load_dfr();
            if dfr.is_none() || AnyClass::get(c"NSTouchBar").is_none() || AnyClass::get(c"NSCustomTouchBarItem").is_none() {
                *cell.borrow_mut() = Some(TbState {
                    dfr: None,
                    target: None,
                    _strip_item: None,
                    strip_btn: None,
                    modal_bar: None,
                    items: Vec::new(),
                    present: false,
                    last_pill: String::new(),
                });
                return false;
            }
            let Some(t_cls) = target_class() else { return false };
            let target: Retained<AnyObject> = msg_send![t_cls, new];
            let Some(ident) = ns_string(ITEM_ID) else { return false };
            let Some(item_cls) = AnyClass::get(c"NSCustomTouchBarItem") else { return false };
            let Some(btn_cls) = AnyClass::get(c"NSButton") else { return false };
            let Some(title) = ns_string("Noklo") else { return false };
            let alloc: *mut AnyObject = msg_send![item_cls, alloc];
            let Some(item) = Retained::from_raw(msg_send![alloc, initWithIdentifier: &*ident]) else { return false };
            let btn_raw: *mut AnyObject = msg_send![
                btn_cls,
                buttonWithTitle: &*title,
                target: &*target,
                action: sel!(nokloToggleBar:),
            ];
            let Some(btn) = Retained::from_raw(btn_raw) else { return false };
            let _: () = msg_send![&*item, setView: &*btn];
            if let Some(sc) = dfr.as_ref().and_then(|d| d.shows_close) {
                sc(true);
            }
            let add_sel = sel!(addSystemTrayItem:);
            let can_add: bool = msg_send![item_cls, respondsToSelector: add_sel];
            if !can_add {
                return false;
            }
            let _: () = msg_send![item_cls, addSystemTrayItem: &*item];
            *cell.borrow_mut() = Some(TbState {
                dfr,
                target: Some(target),
                _strip_item: Some(item),
                strip_btn: Some(btn),
                modal_bar: None,
                items: Vec::new(),
                present: false,
                last_pill: String::new(),
            });
            true
        })
    }

    pub fn update(app: &AppHandle, enabled: bool, pill: String, items: Vec<String>) {
        let _ = app.run_on_main_thread(move || unsafe {
            if !ensure_state() {
                return;
            }
            STATE.with(|cell| {
                let mut guard = cell.borrow_mut();
                let Some(st) = guard.as_mut() else { return };
                let Some(dfr) = &st.dfr else { return };
                st.items = items;
                if let (Some(btn), Some(t)) = (st.strip_btn.as_ref(), (st.last_pill != pill).then(|| ns_string(&pill)).flatten()) {
                    let _: () = msg_send![&**btn, setTitle: &*t];
                    st.last_pill = pill;
                }
                if let Some(ident) = (st.present != enabled).then(|| ns_string(ITEM_ID)).flatten() {
                    (dfr.set_presence)(&*ident, enabled);
                    st.present = enabled;
                }
            });
        });
    }
}

pub fn supported() -> bool {
    cfg!(all(target_os = "macos", not(feature = "mas")))
}

#[cfg(all(target_os = "macos", not(feature = "mas")))]
pub fn update(app: &tauri::AppHandle, enabled: bool, pill: String, items: Vec<String>) {
    mac::update(app, enabled, pill, items);
}

#[cfg(not(all(target_os = "macos", not(feature = "mas"))))]
pub fn update(_app: &tauri::AppHandle, _enabled: bool, _pill: String, _items: Vec<String>) {}
