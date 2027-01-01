//! The activity's window: winit's surface, plus what only the activity can do for it.

use std::sync::Arc;

use android_activity::AndroidApp;
use android_activity::input::{ImeOptions, InputType, TextInputAction};
use jni::objects::JValue;
use jni::{jni_sig, jni_str};
use platform_core::Window;
use platform_winit::WinitWindow;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

/// A winit window on an activity, which keeps the activity at hand for what winit cannot reach on Android: the title is the task's description, the label the recents screen shows the task under.
#[derive(Clone)]
pub struct AndroidWindow {
    surface: WinitWindow,
    app: AndroidApp,
}

impl AndroidWindow {
    /// Wraps winit's `window` together with `app`, the activity it belongs to.
    pub fn new(window: Arc<winit::window::Window>, app: AndroidApp) -> Self {
        Self {
            surface: WinitWindow::new(window, platform_winit::DragSeat::none()),
            app,
        }
    }

    /// The winit window this draws on.
    pub fn surface(&self) -> &WinitWindow {
        &self.surface
    }
}

impl HasWindowHandle for AndroidWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.surface.window_handle()
    }
}

impl HasDisplayHandle for AndroidWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.surface.display_handle()
    }
}

impl Window for AndroidWindow {
    fn redraw_waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        Some(platform_core::window_waker(self))
    }

    fn width(&self) -> u32 {
        self.surface.width()
    }

    fn height(&self) -> u32 {
        self.surface.height()
    }

    fn request_redraw(&self) {
        self.surface.request_redraw();
    }

    fn now(&self) -> std::time::Instant {
        std::time::Instant::now()
    }

    fn wall_now(&self) -> std::time::SystemTime {
        std::time::SystemTime::now()
    }

    fn scale_factor(&self) -> f64 {
        self.surface.scale_factor()
    }

    fn retains_presented_contents(&self) -> bool {
        self.surface.retains_presented_contents()
    }

    fn set_ime_target(&self, input: Option<platform_core::ImeTarget>) {
        match &input {
            Some(input) => {
                let (kind, action) = editor_info(input);
                self.app
                    .set_ime_editor_info(kind, action, ImeOptions::empty());
            }
            None => self.surface.winit().set_ime_allowed(false),
        }
    }

    /// Allowing the input method is how winit shows the soft keyboard, each time it is called.
    fn raise_keyboard(&self) {
        self.surface.winit().set_ime_allowed(true);
    }

    fn set_ground_scheme(&self, scheme: platform_core::ColorScheme) {
        crate::bars::draw_over(&self.app, scheme);
    }

    fn set_title(&self, title: &str) {
        if let Err(error) = describe_task(&self.app, title) {
            tracing::warn!(%error, "could not set the task description");
        }
    }

    fn set_back_handled(&self, is_handled: bool) {
        crate::navigation::handle_back(&self.app, is_handled);
    }
}

/// The input type and the Enter key's action Android's keyboard reads for `input`: the keyboard of its kind, a password keyboard while it is secret, and an Enter that breaks the line in a field of several, the field's own control sending it.
fn editor_info(input: &platform_core::ImeTarget) -> (InputType, TextInputAction) {
    use platform_core::TextKind;
    let number = InputType::TYPE_CLASS_NUMBER;
    let text = InputType::TYPE_CLASS_TEXT;
    let class = match input.kind {
        TextKind::Text => text,
        TextKind::Email => text | InputType::TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
        TextKind::Url => text | InputType::TYPE_TEXT_VARIATION_URI,
        TextKind::Phone => InputType::TYPE_CLASS_PHONE,
        TextKind::Digits => number,
        TextKind::Decimal => number | InputType::TYPE_NUMBER_FLAG_DECIMAL,
        TextKind::Number => {
            number | InputType::TYPE_NUMBER_FLAG_DECIMAL | InputType::TYPE_NUMBER_FLAG_SIGNED
        }
    };
    // A variation is a number in its bits rather than a flag, so a password's takes the place of the kind's.
    let class = match (input.secret, (class & InputType::TYPE_MASK_CLASS) == number) {
        (false, _) => class,
        (true, true) => class | InputType::TYPE_NUMBER_VARIATION_PASSWORD,
        (true, false) => text | InputType::TYPE_TEXT_VARIATION_PASSWORD,
    };
    match input.multiline {
        true => (
            class | InputType::TYPE_TEXT_FLAG_MULTI_LINE,
            TextInputAction::None,
        ),
        false => (class, TextInputAction::Done),
    }
}

// `TaskDescription(String)` rather than its builder, which only exists from API 33.
fn describe_task(app: &AndroidApp, label: &str) -> jni::errors::Result<()> {
    crate::intent::with_activity(app, |env, activity| {
        let label = env.new_string(label)?;
        let description = env.new_object(
            jni_str!("android/app/ActivityManager$TaskDescription"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::Object(&label)],
        )?;
        env.call_method(
            activity,
            jni_str!("setTaskDescription"),
            jni_sig!("(Landroid/app/ActivityManager$TaskDescription;)V"),
            &[JValue::Object(&description)],
        )?;
        Ok(())
    })
}
