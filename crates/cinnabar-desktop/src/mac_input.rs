use objc2::{ffi, runtime::AnyClass, sel};

pub fn register_middle_drag() {
    let Some(view) = AnyClass::get(c"GPUIView") else {
        return;
    };
    let Some(handler) = view.instance_method(sel!(otherMouseDown:)) else {
        return;
    };

    // GPUI 0.2.2 decodes NSOtherMouseDragged but omits this selector on GPUIView.
    // See https://github.com/zed-industries/zed/issues/52643.
    // SAFETY: Both selectors accept the same NSEvent argument. GPUI's handler
    // dispatches by the event's type, and adding a method preserves any existing override.
    unsafe {
        ffi::class_addMethod(
            std::ptr::from_ref(view).cast_mut(),
            sel!(otherMouseDragged:),
            handler.implementation(),
            ffi::method_getTypeEncoding(handler),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpui_view_forwards_middle_drag_to_its_native_event_handler() {
        register_middle_drag();
        let view = AnyClass::get(c"GPUIView").expect("GPUI registers its AppKit view class");
        let drag = view.instance_method(sel!(otherMouseDragged:)).unwrap();
        let down = view.instance_method(sel!(otherMouseDown:)).unwrap();
        assert!(std::ptr::fn_addr_eq(
            drag.implementation(),
            down.implementation()
        ));
    }
}
