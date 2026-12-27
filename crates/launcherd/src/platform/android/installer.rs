//! Installs an update through Android's own installer. Android takes it only when it carries the same signature
//! key as the installed app; the release's signature and SHA-256 were checked before (`update/mod.rs`).
//!
//! The person allows Tenfoot to install apps once, on Android's own page. From Android 12 on an app may then update
//! itself without a question; before that, and whenever Android wants to, it asks. A finished update ends this
//! process, so `run` returns only when nothing was installed.
//!
//! Needs device test.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use jni::objects::{JObject, JValue};
use jni::{Env, jni_sig, jni_str};
use launcher_core::android::{home, java, package_manager, text};

use crate::update::RunInstaller;

/// Written by `InstallResult.java` when an install did not go through: Android's status, then its message.
const RESULT: &str = "install-result";
/// How long the person may think about Android's question.
const ANSWER_WITHIN: Duration = Duration::from_secs(5 * 60);

/// `SessionParams.MODE_FULL_INSTALL`, `USER_ACTION_NOT_REQUIRED`, and the version that has the second.
const FULL_INSTALL: i32 = 1;
const NO_QUESTION: i32 = 2;
const ANDROID_12: i32 = 31;
/// `FLAG_UPDATE_CURRENT | FLAG_MUTABLE`: the installer writes its answer into the intent.
const FILLED_IN_LATER: i32 = 0x0800_0000 | 0x0200_0000;
const NEW_TASK: i32 = 0x1000_0000;
/// `PackageInstaller.STATUS_FAILURE_ABORTED`, `_STORAGE`, `_CONFLICT`.
const ABORTED: i32 = 3;
const CONFLICT: i32 = 5;
const STORAGE: i32 = 6;

pub struct ApkInstaller;

impl RunInstaller for ApkInstaller {
    fn waits(&self) -> bool {
        true
    }

    fn run(&self, installer: &Path, _: &Path) -> Result<(), String> {
        let failed = |e: String| {
            eprintln!("launcherd: Android's installer: {e}");
            "Android could not start the update. Try again later.".to_string()
        };
        if !java(may_install).map_err(failed)? {
            // Some TVs have no such page to open.
            return Err(match java(open_permission_page) {
                Ok(()) => "Turn on Tenfoot on the page that opened, then come back and choose Check for updates.",
                Err(_) => "In the TV's settings, allow Tenfoot to install unknown apps, then choose Check for updates.",
            }
            .into());
        }
        let result = home().ok_or("Tenfoot has no folder on this TV.")?.join(RESULT);
        let _ = std::fs::remove_file(&result);
        let file = File::open(installer).map_err(|e| failed(e.to_string()))?;
        let session = java(|env, context| install(env, context, file)).map_err(failed)?;
        let asked = Instant::now();
        while asked.elapsed() < ANSWER_WITHIN {
            if let Ok(answer) = std::fs::read_to_string(&result) {
                eprintln!("launcherd: Android did not install the update: {}", answer.trim());
                return Err(reason(&answer));
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = java(|env, context| abandon(env, context, session));
        Err("Android's question was not answered. Choose Check for updates to try again.".into())
    }
}

fn reason(answer: &str) -> String {
    match answer.lines().next().and_then(|s| s.trim().parse().ok()) {
        Some(ABORTED) => "The update was not installed. Choose Check for updates to try again.",
        Some(CONFLICT) => {
            "This Tenfoot was signed with another key, so Android can't update it. Remove it, then install the new one."
        }
        Some(STORAGE) => "There is not enough free space on this TV for the update.",
        _ => "Android did not install the update. Try again later.",
    }
    .into()
}

fn may_install<'l>(env: &mut Env<'l>, context: &JObject<'l>) -> jni::errors::Result<bool> {
    let packages = package_manager(env, context)?;
    env.call_method(&packages, jni_str!("canRequestPackageInstalls"), jni_sig!("()Z"), &[])?.z()
}

fn open_permission_page<'l>(env: &mut Env<'l>, context: &JObject<'l>) -> jni::errors::Result<()> {
    let own = own_name(env, context)?;
    let address = env.new_string(format!("package:{own}"))?;
    let sig = jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;");
    let uri = env
        .call_static_method(jni_str!("android/net/Uri"), jni_str!("parse"), sig, &[JValue::Object(&address)])?
        .l()?;
    let action = env.new_string("android.settings.MANAGE_UNKNOWN_APP_SOURCES")?;
    let intent = env.new_object(
        jni_str!("android/content/Intent"),
        jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
        &[JValue::Object(&action), JValue::Object(&uri)],
    )?;
    let sig = jni_sig!("(I)Landroid/content/Intent;");
    env.call_method(&intent, jni_str!("addFlags"), sig, &[JValue::Int(NEW_TASK)])?;
    let sig = jni_sig!("(Landroid/content/Intent;)V");
    env.call_method(context, jni_str!("startActivity"), sig, &[JValue::Object(&intent)])?;
    Ok(())
}

fn own_name(env: &mut Env, context: &JObject) -> jni::errors::Result<String> {
    let name = env.call_method(context, jni_str!("getPackageName"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
    text(env, &name)
}

fn package_installer<'l>(env: &mut Env<'l>, context: &JObject<'l>) -> jni::errors::Result<JObject<'l>> {
    let packages = package_manager(env, context)?;
    let sig = jni_sig!("()Landroid/content/pm/PackageInstaller;");
    env.call_method(&packages, jni_str!("getPackageInstaller"), sig, &[])?.l()
}

/// Ends a session that did not install, with its copy of the package.
fn abandon<'l>(env: &mut Env<'l>, context: &JObject<'l>, session: i32) -> jni::errors::Result<()> {
    let installer = package_installer(env, context)?;
    env.call_method(&installer, jni_str!("abandonSession"), jni_sig!("(I)V"), &[JValue::Int(session)])?;
    Ok(())
}

/// Hands the package to Android and asks for the install. The answer goes to `InstallResult.java`.
fn install<'l>(env: &mut Env<'l>, context: &JObject<'l>, file: File) -> jni::errors::Result<i32> {
    let installer = package_installer(env, context)?;
    let class = jni_str!("android/content/pm/PackageInstaller$SessionParams");
    let params = env.new_object(class, jni_sig!("(I)V"), &[JValue::Int(FULL_INSTALL)])?;
    let own = own_name(env, context)?;
    let own = env.new_string(own)?;
    let sig = jni_sig!("(Ljava/lang/String;)V");
    env.call_method(&params, jni_str!("setAppPackageName"), sig, &[JValue::Object(&own)])?;
    let version = jni_str!("android/os/Build$VERSION");
    if env.get_static_field(version, jni_str!("SDK_INT"), jni_sig!("I"))?.i()? >= ANDROID_12 {
        let sig = jni_sig!("(I)V");
        env.call_method(&params, jni_str!("setRequireUserAction"), sig, &[JValue::Int(NO_QUESTION)])?;
    }
    let sig = jni_sig!("(Landroid/content/pm/PackageInstaller$SessionParams;)I");
    let id = env.call_method(&installer, jni_str!("createSession"), sig, &[JValue::Object(&params)])?.i()?;
    let done = commit(env, context, &installer, id, file);
    if done.is_err() {
        env.exception_clear();
        let _ = abandon(env, context, id);
    }
    done.map(|()| id)
}

fn commit<'l>(
    env: &mut Env<'l>,
    context: &JObject<'l>,
    installer: &JObject<'l>,
    id: i32,
    mut file: File,
) -> jni::errors::Result<()> {
    let sig = jni_sig!("(I)Landroid/content/pm/PackageInstaller$Session;");
    let session = env.call_method(installer, jni_str!("openSession"), sig, &[JValue::Int(id)])?.l()?;

    let name = env.new_string("tenfoot.apk")?;
    let sig = jni_sig!("(Ljava/lang/String;JJ)Ljava/io/OutputStream;");
    let args = [JValue::Object(&name), JValue::Long(0), JValue::Long(-1)];
    let out = env.call_method(&session, jni_str!("openWrite"), sig, &args)?.l()?;
    let mut piece = vec![0; 256 * 1024];
    loop {
        // A short read ends here too: Android then refuses the incomplete package by its signature.
        let read = file.read(&mut piece).unwrap_or(0);
        if read == 0 {
            break;
        }
        // Its own frame: Java's copies are freed after each piece.
        env.with_local_frame(4, |env| {
            let bytes = env.byte_array_from_slice(&piece[..read])?;
            env.call_method(&out, jni_str!("write"), jni_sig!("([B)V"), &[JValue::Object(&bytes)])?;
            Ok::<_, jni::errors::Error>(())
        })?;
    }
    let sig = jni_sig!("(Ljava/io/OutputStream;)V");
    env.call_method(&session, jni_str!("fsync"), sig, &[JValue::Object(&out)])?;
    env.call_method(&out, jni_str!("close"), jni_sig!("()V"), &[])?;

    let answer = env.new_object(jni_str!("android/content/Intent"), jni_sig!("()V"), &[])?;
    let receiver = env.new_string("tv.tenfoot.launcher.InstallResult")?;
    let sig = jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;");
    let args = [JValue::Object(context), JValue::Object(&receiver)];
    env.call_method(&answer, jni_str!("setClassName"), sig, &args)?;
    let sig = jni_sig!("(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;");
    let args = [JValue::Object(context), JValue::Int(id), JValue::Object(&answer), JValue::Int(FILLED_IN_LATER)];
    let pending =
        env.call_static_method(jni_str!("android/app/PendingIntent"), jni_str!("getBroadcast"), sig, &args)?.l()?;
    let sig = jni_sig!("()Landroid/content/IntentSender;");
    let sender = env.call_method(&pending, jni_str!("getIntentSender"), sig, &[])?.l()?;
    let sig = jni_sig!("(Landroid/content/IntentSender;)V");
    env.call_method(&session, jni_str!("commit"), sig, &[JValue::Object(&sender)])?;
    env.call_method(&session, jni_str!("close"), jni_sig!("()V"), &[])?;
    Ok(())
}
