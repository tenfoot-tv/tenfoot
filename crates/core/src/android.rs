//! Android's own side, reached through its Java classes: the app's folder,
//! the apps' names and icons, and the certificates for secure connections.
//! Starting an app is the daemon's (`launcherd::platform::android`).
//!
//! No unsafe code: Slint has already told the `jni` crate which Java machine
//! runs, so `slint::android::init` must come before anything here.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use image::RgbaImage;
use jni::objects::{JByteArray, JObject, JString, JValue};
use jni::{Env, JavaVM, jni_sig, jni_str};

use crate::icons::{ExeIcons, ICON_SIZE, picture};

/// Android 14 moved its certificates; the old folder is the fallback.
const CERTIFICATES: [&str; 2] = ["/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts"];

static HOME: OnceLock<PathBuf> = OnceLock::new();

/// The app's own folder, said once at start; `ConfigPaths::from_env` uses it.
pub fn set_home(folder: PathBuf) {
    let _ = HOME.set(folder);
}

pub fn home() -> Option<&'static Path> {
    HOME.get().map(PathBuf::as_path)
}

/// Calls Java with the app's `Context`. An exception there becomes the `Err`.
pub fn java<T>(call: impl for<'l> FnOnce(&mut Env<'l>, &JObject<'l>) -> jni::errors::Result<T>) -> Result<T, String> {
    let machine = JavaVM::singleton().map_err(|e| format!("Android's Java is not ready ({e})"))?;
    machine
        .attach_current_thread(|env| {
            let done = context(env).and_then(|context| call(env, &context));
            if done.is_err() {
                env.exception_clear();
            }
            done
        })
        .map_err(|e: jni::errors::Error| e.to_string())
}

fn context<'l>(env: &mut Env<'l>) -> jni::errors::Result<JObject<'l>> {
    env.call_static_method(
        jni_str!("android/app/ActivityThread"),
        jni_str!("currentApplication"),
        jni_sig!("()Landroid/app/Application;"),
        &[],
    )?
    .l()
}

/// A Java object's `toString()`; empty for `null`.
pub fn text(env: &mut Env, object: &JObject) -> jni::errors::Result<String> {
    if object.is_null() {
        return Ok(String::new());
    }
    let string = env.call_method(object, jni_str!("toString"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
    env.cast_local::<JString>(string)?.try_to_string(env)
}

pub fn package_manager<'l>(env: &mut Env<'l>, context: &JObject) -> jni::errors::Result<JObject<'l>> {
    let sig = jni_sig!("()Landroid/content/pm/PackageManager;");
    env.call_method(context, jni_str!("getPackageManager"), sig, &[])?.l()
}

/// One of an app's screens: `package!activity`, the form an app's ID has in a
/// tile (`Launch::StoreApp`).
pub fn split_id(id: &str) -> Result<(&str, &str), String> {
    id.split_once('!').ok_or_else(|| format!("{id} is not an Android app"))
}

pub fn component<'l>(env: &mut Env<'l>, package: &str, activity: &str) -> jni::errors::Result<JObject<'l>> {
    let package = env.new_string(package)?;
    let activity = env.new_string(activity)?;
    env.new_object(
        jni_str!("android/content/ComponentName"),
        jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
        &[JValue::Object(&package), JValue::Object(&activity)],
    )
}

/// The icon Android shows for an app, by the ID in its tile.
pub struct AndroidIcons;

impl ExeIcons for AndroidIcons {
    fn extract(&self, path: &Path) -> Result<RgbaImage, String> {
        let id = path.to_string_lossy();
        let (package, activity) = split_id(&id)?;
        let png = java(|env, context| {
            let packages = package_manager(env, context)?;
            let app = component(env, package, activity)?;
            let sig = jni_sig!("(Landroid/content/ComponentName;)Landroid/graphics/drawable/Drawable;");
            let icon = env.call_method(&packages, jni_str!("getActivityIcon"), sig, &[JValue::Object(&app)])?.l()?;
            draw(env, &icon)
        })?;
        picture::decode(&png)
    }
}

/// A `Drawable` as a PNG. Android draws it, so icons in layers come out whole.
fn draw(env: &mut Env, drawable: &JObject) -> jni::errors::Result<Vec<u8>> {
    let side = ICON_SIZE.cast_signed();
    let format = env
        .get_static_field(
            jni_str!("android/graphics/Bitmap$Config"),
            jni_str!("ARGB_8888"),
            jni_sig!("Landroid/graphics/Bitmap$Config;"),
        )?
        .l()?;
    let bitmap = env
        .call_static_method(
            jni_str!("android/graphics/Bitmap"),
            jni_str!("createBitmap"),
            jni_sig!("(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;"),
            &[JValue::Int(side), JValue::Int(side), JValue::Object(&format)],
        )?
        .l()?;
    let canvas = env.new_object(
        jni_str!("android/graphics/Canvas"),
        jni_sig!("(Landroid/graphics/Bitmap;)V"),
        &[JValue::Object(&bitmap)],
    )?;
    let bounds = [JValue::Int(0), JValue::Int(0), JValue::Int(side), JValue::Int(side)];
    env.call_method(drawable, jni_str!("setBounds"), jni_sig!("(IIII)V"), &bounds)?;
    env.call_method(drawable, jni_str!("draw"), jni_sig!("(Landroid/graphics/Canvas;)V"), &[JValue::Object(&canvas)])?;
    let png = env
        .get_static_field(
            jni_str!("android/graphics/Bitmap$CompressFormat"),
            jni_str!("PNG"),
            jni_sig!("Landroid/graphics/Bitmap$CompressFormat;"),
        )?
        .l()?;
    let out = env.new_object(jni_str!("java/io/ByteArrayOutputStream"), jni_sig!("()V"), &[])?;
    env.call_method(
        &bitmap,
        jni_str!("compress"),
        jni_sig!("(Landroid/graphics/Bitmap$CompressFormat;ILjava/io/OutputStream;)Z"),
        &[JValue::Object(&png), JValue::Int(100), JValue::Object(&out)],
    )?;
    let bytes = env.call_method(&out, jni_str!("toByteArray"), jni_sig!("()[B"), &[])?.l()?;
    let bytes = env.cast_local::<JByteArray>(bytes)?;
    env.convert_byte_array(&bytes)
}

/// The certificates Android trusts, as PEM files. Its own checker needs a
/// Java part this app does not carry.
pub fn certificates() -> &'static [Vec<u8>] {
    static FOUND: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    FOUND.get_or_init(|| {
        let read = |folder: &&str| -> Vec<Vec<u8>> {
            let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
            files.filter_map(|f| std::fs::read(f.path()).ok()).collect()
        };
        CERTIFICATES.iter().map(read).find(|found| !found.is_empty()).unwrap_or_default()
    })
}
