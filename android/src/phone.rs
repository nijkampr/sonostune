//! The phone's side of a search, over JNI: the multicast lock, the speakers' own announcements and what the phone
//! is connected to. Each is a static method of nl.itsrene.tune.Bridge, which hands it to Finder.java.
//!
//! The search runs on a thread of ours, not one Java made, so the Bridge class is found once, in
//! `windowCreated` (a call that comes from Java), and kept: a thread of ours can't look up an app's class by name.
//! A call that fails (Java threw, or the phone has no such service) is logged and answered as "nothing": a search
//! then carries on without the lock or without the second way, and never stops the window.

use std::time::Duration;

use jni::objects::{JClass, JObject, JString};
use jni::refs::Global;
use jni::{jni_sig, jni_str, Env, JValue, JavaVM};
use sonostune::app::clock::Alarms;
use sonostune::app::find::{Link, Phone};
use sonostune::app::phone_mic::{Access, PhoneMic};
use sonostune::app::phone_voice::{PhoneVoice, Progress};
use sonostune::R;

pub struct AndroidPhone {
    vm: JavaVM,
    bridge: Global<JClass<'static>>,
    /// The tag writer's state, for a second: the window asks on every repaint.
    tag_state: sonostune::app::tag::StateCache,
    /// Whether an engine is installed, for a second: the Say page asks on every repaint.
    engine_state: sonostune::app::tag::StateCache,
}

impl AndroidPhone {
    /// `bridge` is the Bridge class, from a call Java made (so its class loader is the app's).
    pub fn new(env: &mut Env, bridge: &JClass) -> jni::errors::Result<AndroidPhone> {
        Ok(AndroidPhone { vm: env.get_java_vm()?, bridge: env.new_global_ref(bridge)?, tag_state: sonostune::app::tag::StateCache::new(), engine_state: sonostune::app::tag::StateCache::new() })
    }

    /// Run `call` on this thread, attached to Java. A Java exception is cleared and logged, not left pending.
    fn call<T>(&self, what: &str, call: impl FnOnce(&mut Env, &JClass) -> jni::errors::Result<T>) -> Option<T> {
        let done = self.vm.attach_current_thread(|env| -> jni::errors::Result<Option<T>> {
            let out = call(env, &self.bridge);
            if env.exception_check() {
                env.exception_clear();
                log::warn!("{what}: Java threw");
                return Ok(None);
            }
            out.map(Some)
        });
        match done {
            Ok(v) => v,
            Err(e) => {
                log::warn!("{what}: {e}");
                None
            }
        }
    }
}

/// Hand the phone to the search: once, as the window starts. Without it (this fails) a search works as on a computer.
pub fn register(env: &mut Env, bridge: &JClass) {
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::find::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's help with searching is not available: {e}"),
    }
    // measuring asks the phone for the microphone (#38)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::phone_mic::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's microphone is not available: {e}"),
    }
    // a shared file is read through the phone, after the person said yes (#41)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::incoming::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's way of reading a shared file is not available: {e}"),
    }
    // writing a profile to an NFC tag (#145)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::tag::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's way of writing a tag is not available: {e}"),
    }
    // saying something goes through the phone's text to speech (#307)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::phone_voice::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's voice is not available: {e}"),
    }
    // the text boxes use the phone's clipboard and ask its keyboard to restart (#311)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::phone_text::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's clipboard is not available: {e}"),
    }
    // a slider that passes zero asks the phone for a tick of vibration (#312)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::phone_touch::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's touch feedback is not available: {e}"),
    }
    // the backup page uses the phone's file picker (#280)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::phone_backup::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's file picker is not available: {e}"),
    }
    // the clock rules ask the phone for alarms (#88)
    match AndroidPhone::new(env, bridge) {
        Ok(phone) => sonostune::app::clock::install(std::sync::Arc::new(phone)),
        Err(e) => log::warn!("the phone's help with clock rules is not available: {e}"),
    }
}

impl Phone for AndroidPhone {
    fn hold_multicast(&self) {
        self.call("multicast lock", |env, bridge| env.call_static_method(bridge, jni_str!("multicast"), jni_sig!("(Z)V"), &[JValue::Bool(true)]).map(|_| ()));
    }

    fn before_search(&self) {
        self.call("home network question", |env, bridge| env.call_static_method(bridge, jni_str!("awaitLocalNetwork"), jni_sig!("()V"), &[]).map(|_| ()));
    }

    fn release_multicast(&self) {
        self.call("multicast lock", |env, bridge| env.call_static_method(bridge, jni_str!("multicast"), jni_sig!("(Z)V"), &[JValue::Bool(false)]).map(|_| ()));
    }

    fn service_addresses(&self, wait: Duration) -> R<Vec<String>> {
        let ms = wait.as_millis().min(i32::MAX as u128) as i32;
        let lines = self
            .call("service search", |env, bridge| {
                let out = env.call_static_method(bridge, jni_str!("serviceAddresses"), jni_sig!("(I)Ljava/lang/String;"), &[JValue::Int(ms)])?.l()?;
                if out.is_null() {
                    return Ok(None);
                }
                let text = env.cast_local::<JString>(out)?;
                Ok(Some(text.to_string()))
            })
            .flatten();
        match lines {
            Some(text) => Ok(text.lines().map(str::to_string).collect()),
            None => Err("the phone could not look for speakers".into()),
        }
    }

    fn speaker_chosen(&self, address: &str, unit: &str) {
        self.call("speaker chosen", |env, bridge| {
            let (address, unit) = (JObject::from(JString::from_str(env, address)?), JObject::from(JString::from_str(env, unit)?));
            env.call_static_method(bridge, jni_str!("speakerChosen"), jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"), &[JValue::Object(&address), JValue::Object(&unit)]).map(|_| ())
        });
    }

    fn link(&self) -> Link {
        let code = self.call("network state", |env, bridge| env.call_static_method(bridge, jni_str!("link"), jni_sig!("()I"), &[])?.i());
        code.map_or(Link::Unknown, Link::from_code)
    }
}

impl PhoneMic for AndroidPhone {
    fn access(&self) -> Access {
        // when the phone can't say, the question is simply asked: it answers for itself
        self.call("microphone access", |env, bridge| env.call_static_method(bridge, jni_str!("micAccess"), jni_sig!("()I"), &[])?.i()).map_or(Access::NotAsked, Access::from_code)
    }

    fn ask(&self) {
        self.call("microphone question", |env, bridge| env.call_static_method(bridge, jni_str!("askMic"), jni_sig!("()V"), &[]).map(|_| ()));
    }

    fn open_settings(&self) {
        self.call("microphone settings", |env, bridge| env.call_static_method(bridge, jni_str!("openMicSettings"), jni_sig!("()V"), &[]).map(|_| ()));
    }

    fn input(&self) -> Option<String> {
        self.call("microphone name", |env, bridge| {
            let out = env.call_static_method(bridge, jni_str!("micInput"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
            if out.is_null() {
                return Ok(None);
            }
            let text = env.cast_local::<JString>(out)?;
            Ok(Some(text.to_string()))
        })
        .flatten()
    }

    fn facts(&self) -> Option<String> {
        self.call("microphone numbers", |env, bridge| {
            let out = env.call_static_method(bridge, jni_str!("micFacts"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
            if out.is_null() {
                return Ok(None);
            }
            let text = env.cast_local::<JString>(out)?;
            Ok(Some(text.to_string()))
        })
        .flatten()
    }
}

impl sonostune::app::incoming::Files for AndroidPhone {
    fn open(&self, uri: &str) -> Option<sonostune::app::incoming::Opened> {
        use std::os::fd::FromRawFd;
        let fd = self.call("shared file", |env, bridge| {
            let uri = JObject::from(JString::from_str(env, uri)?);
            env.call_static_method(bridge, jni_str!("openShared"), jni_sig!("(Ljava/lang/String;)I"), &[JValue::Object(&uri)])?.i()
        })?;
        if fd < 0 {
            return None;
        }
        // the descriptor is ours to close: the file does that when it is dropped
        let file = unsafe { std::fs::File::from_raw_fd(fd) };
        // the size comes from the open file itself (fstat): a plain file has one, a pipe does not and is refused
        let size = file.metadata().ok().filter(|m| m.is_file()).map(|m| m.len());
        Some(sonostune::app::incoming::Opened { reader: Box::new(file), size })
    }
}

impl sonostune::app::tag::Phone for AndroidPhone {
    fn write(&self, link: &str) {
        self.tag_state.clear();
        self.call("write a tag", |env, bridge| {
            let link = JObject::from(JString::from_str(env, link)?);
            env.call_static_method(bridge, jni_str!("writeTag"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&link)]).map(|_| ())
        });
    }

    fn state(&self) -> i32 {
        // a phone that can't say has no tag writer to show
        self.tag_state.get(|| self.call("tag writer state", |env, bridge| env.call_static_method(bridge, jni_str!("tagState"), jni_sig!("()I"), &[])?.i()).unwrap_or(7))
    }

    fn cancel(&self) {
        self.tag_state.clear();
        self.call("cancel the tag writer", |env, bridge| env.call_static_method(bridge, jni_str!("cancelTag"), jni_sig!("()V"), &[]).map(|_| ()));
    }
}

impl PhoneVoice for AndroidPhone {
    fn engine(&self) -> bool {
        // a phone that can't say has no voice to offer
        self.engine_state.get(|| i32::from(self.call("text to speech engine", |env, bridge| env.call_static_method(bridge, jni_str!("speechEngine"), jni_sig!("()Z"), &[])?.z()).unwrap_or(false))) != 0
    }

    fn begin(&self, text: &str, language: &str, file: &std::path::Path) -> bool {
        // the text goes to Java and nowhere else: it is never logged
        self.call("text to speech", |env, bridge| {
            let (text, language, file) = (JObject::from(JString::from_str(env, text)?), JObject::from(JString::from_str(env, language)?), JObject::from(JString::from_str(env, &file.to_string_lossy())?));
            env.call_static_method(
                bridge,
                jni_str!("speechBegin"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z"),
                &[JValue::Object(&text), JValue::Object(&language), JValue::Object(&file)],
            )?
            .z()
        })
        .unwrap_or(false)
    }

    fn progress(&self) -> Progress {
        // a phone that can't answer has failed
        self.call("text to speech progress", |env, bridge| env.call_static_method(bridge, jni_str!("speechState"), jni_sig!("()I"), &[])?.i()).map_or(Progress::Failed, Progress::from_code)
    }

    fn cancel(&self) {
        self.call("stop text to speech", |env, bridge| env.call_static_method(bridge, jni_str!("speechCancel"), jni_sig!("()V"), &[]).map(|_| ()));
    }

    fn awake(&self, on: bool) {
        self.call("keep the phone awake", |env, bridge| env.call_static_method(bridge, jni_str!("speechAwake"), jni_sig!("(Z)V"), &[JValue::Bool(on)]).map(|_| ()));
    }
}

impl sonostune::app::phone_text::PhoneText for AndroidPhone {
    fn copy(&self, text: &str) -> bool {
        // the text goes to Java and nowhere else: it is never logged. A call that failed is not a copy.
        self.call("copy text", |env, bridge| {
            let text = JObject::from(JString::from_str(env, text)?);
            env.call_static_method(bridge, jni_str!("copyText"), jni_sig!("(Ljava/lang/String;)Z"), &[JValue::Object(&text)])?.z()
        })
        .unwrap_or(false)
    }

    fn paste(&self) -> Option<String> {
        self.call("paste text", |env, bridge| {
            let out = env.call_static_method(bridge, jni_str!("pasteText"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
            if out.is_null() {
                return Ok(None);
            }
            let text = env.cast_local::<JString>(out)?;
            Ok(Some(text.to_string()))
        })
        .flatten()
    }

    fn restart_keyboard(&self) {
        self.call("restart the keyboard", |env, bridge| env.call_static_method(bridge, jni_str!("restartKeyboard"), jni_sig!("()V"), &[]).map(|_| ()));
    }
}

impl sonostune::app::phone_backup::PhoneFiles for AndroidPhone {
    fn begin_save(&self, name: &str, text: &str) -> bool {
        // the text of a backup goes to Java and nowhere else: it is never logged
        self.call("open the save picker", |env, bridge| {
            let (name, text) = (JObject::from(JString::from_str(env, name)?), JObject::from(JString::from_str(env, text)?));
            env.call_static_method(bridge, jni_str!("backupBeginSave"), jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"), &[JValue::Object(&name), JValue::Object(&text)])?.z()
        })
        .unwrap_or(false)
    }

    fn begin_open(&self) -> bool {
        self.call("open the file picker", |env, bridge| env.call_static_method(bridge, jni_str!("backupBeginOpen"), jni_sig!("()Z"), &[])?.z()).unwrap_or(false)
    }

    fn state(&self) -> sonostune::app::phone_backup::State {
        // a phone that can't answer says so: the window tells the person it does not know how it went (not that the app was closed)
        self.call("file picker state", |env, bridge| env.call_static_method(bridge, jni_str!("backupState"), jni_sig!("()I"), &[])?.i()).map_or(sonostune::app::phone_backup::State::Unavailable, sonostune::app::phone_backup::State::from_code)
    }

    fn take_text(&self) -> Option<String> {
        self.call("read the picked file", |env, bridge| {
            let out = env.call_static_method(bridge, jni_str!("backupText"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
            if out.is_null() {
                return Ok(None);
            }
            let text = env.cast_local::<JString>(out)?;
            Ok(Some(text.to_string()))
        })
        .flatten()
    }
}

impl Alarms for AndroidPhone {
    fn rules_changed(&self) {
        self.call("clock rules changed", |env, bridge| env.call_static_method(bridge, jni_str!("clockRulesChanged"), jni_sig!("()V"), &[]).map(|_| ()));
    }

    fn may_be_late(&self) -> bool {
        // when the phone can't say, nothing is claimed
        self.call("clock precision", |env, bridge| env.call_static_method(bridge, jni_str!("clockMayBeLate"), jni_sig!("()Z"), &[])?.z()).unwrap_or(false)
    }
}

impl sonostune::app::phone_touch::Touch for AndroidPhone {
    fn tick(&self) {
        // a phone that can't give one gives none
        self.call("touch feedback", |env, bridge| env.call_static_method(bridge, jni_str!("tick"), jni_sig!("()V"), &[]).map(|_| ()));
    }
}
